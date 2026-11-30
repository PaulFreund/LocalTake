[CmdletBinding()]
param(
    [ValidateSet('baseline','sha2','core-sha2')][string]$Variant = 'baseline',
    [string]$SdkRoot = $env:ANDROID_HOME
)
$ErrorActionPreference = 'Stop'
if (-not $IsWindows) { throw 'This fixture builder uses the Windows Android NDK.' }
$taskRoot = Split-Path -Parent $PSScriptRoot
if (-not $SdkRoot) { $SdkRoot = Join-Path $env:LOCALAPPDATA 'Android\Sdk' }
$taskSdk = (Resolve-Path -LiteralPath $SdkRoot).Path
$taskLlvm = Join-Path $taskSdk 'ndk\30.0.16248370\toolchains\llvm\prebuilt\windows-x86_64\bin'
$taskTools = Join-Path $taskSdk 'build-tools\36.0.0'
$taskJar = Join-Path $taskSdk 'platforms\android-36\android.jar'
$taskKey = Join-Path $env:USERPROFILE '.android\debug.keystore'
if (-not (Test-Path -LiteralPath $taskKey)) { throw 'Existing debug key required; never create or replace a key.' }
$taskStage = Join-Path $taskRoot ('work\original-cost-' + [guid]::NewGuid().ToString('N'))
New-Item -ItemType Directory -Path $taskStage | Out-Null
$taskSet = @{
    CARGO_INCREMENTAL='0'; CARGO_BUILD_JOBS='2'; CARGO_PROFILE_DEV_DEBUG='0'
    CARGO_ENCODED_RUSTFLAGS=('-C' + [char]31 + 'link-arg=-Wl,-z,max-page-size=16384')
    CARGO_TARGET_AARCH64_LINUX_ANDROID_LINKER=(Join-Path $taskLlvm 'aarch64-linux-android26-clang.cmd')
    CC_aarch64_linux_android=(Join-Path $taskLlvm 'aarch64-linux-android26-clang.cmd')
    CXX_aarch64_linux_android=(Join-Path $taskLlvm 'aarch64-linux-android26-clang++.cmd')
    AR_aarch64_linux_android=(Join-Path $taskLlvm 'llvm-ar.exe')
    LOCALTAKE_COST_VARIANT=$Variant
    PATH=($taskLlvm + ';' + $env:PATH)
}
$taskOld = @{}
function Invoke-CostTool([string]$Tool, [string[]]$ToolArgs) {
    & $Tool @ToolArgs
    if ($LASTEXITCODE -ne 0) { throw "Fixture build failed: $Tool (exit $LASTEXITCODE)" }
}
Push-Location -LiteralPath $taskRoot
try {
    foreach ($taskName in $taskSet.Keys) {
        $taskOld[$taskName]=[Environment]::GetEnvironmentVariable($taskName,'Process')
        [Environment]::SetEnvironmentVariable($taskName,$taskSet[$taskName],'Process')
    }
    $taskCoreOpt = if ($Variant -eq 'core-sha2') { '3' } else { '0' }
    $taskShaOpt = if ($Variant -eq 'baseline') { '0' } else { '3' }
    $taskRootLock = Join-Path $taskRoot 'Cargo.lock'
    $taskRootLockHash = (Get-FileHash -LiteralPath $taskRootLock -Algorithm SHA256).Hash
    $taskCargoManifest = Join-Path $taskStage 'Cargo.toml'
    $taskCorePath = (Join-Path $taskRoot 'packages\native-core') | ConvertTo-Json -Compress
    $taskProbePath = (Join-Path $PSScriptRoot 'native-original-cost-probe.rs') | ConvertTo-Json -Compress
    @"
[workspace]
[package]
name = "localtake-original-cost-probe"
version = "0.0.0"
edition = "2024"
publish = false
[lib]
name = "original_cost_probe"
path = $taskProbePath
crate-type = ["cdylib"]
[dependencies]
localtake-native-core = { path = $taskCorePath, features = ["originals-profiling"] }
serde_json = "=1.0.154"
uuid = { version = "=1.29.0", features = ["v4", "serde"] }
ndk-sys = "=0.6.0"
"@ | Set-Content -LiteralPath $taskCargoManifest -Encoding utf8NoBOM
    Copy-Item -LiteralPath $taskRootLock -Destination (Join-Path $taskStage 'Cargo.lock')
    # Resolution may only update the separate fixture lock, adding this probe.
    # All subsequent builds use that resolved lock with --locked.
    Invoke-CostTool 'cargo' @('metadata','--manifest-path',$taskCargoManifest,'--offline','--format-version','1') | Out-File -LiteralPath (Join-Path $taskStage 'metadata.json') -Encoding utf8
    $taskArgs=@('build','--manifest-path',$taskCargoManifest,'--target-dir',(Join-Path $taskRoot 'target'),'--lib','--target','aarch64-linux-android','--offline','--locked','--message-format=json-render-diagnostics',
        '--config',('profile.dev.package.localtake-native-core.opt-level='+$taskCoreOpt),
        '--config',('profile.dev.package.sha2.opt-level='+$taskShaOpt))
    $taskArtifactLog = Join-Path $taskStage 'cargo-artifacts.jsonl'
    $taskArtifacts = [Collections.Generic.List[object]]::new()
    & cargo @taskArgs | ForEach-Object {
        $taskLine=[string]$_
        Add-Content -LiteralPath $taskArtifactLog -Value $taskLine -Encoding utf8
        if ($taskLine.StartsWith('{')) {
            $taskEvent=$taskLine | ConvertFrom-Json
            if ($taskEvent.reason -eq 'compiler-artifact') { $taskArtifacts.Add($taskEvent) }
            elseif ($taskEvent.reason -eq 'compiler-message') { Write-Host $taskEvent.message.rendered }
        }
    }
    if ($LASTEXITCODE -ne 0) { throw "Core fixture build failed (exit $LASTEXITCODE)" }
    if ((Get-FileHash -LiteralPath $taskRootLock -Algorithm SHA256).Hash -cne $taskRootLockHash) { throw 'Root lockfile changed' }
    Invoke-CostTool 'cargo' @('metadata','--manifest-path',$taskCargoManifest,'--locked','--offline','--format-version','1','--no-deps') | Out-File -LiteralPath (Join-Path $taskStage 'metadata-locked.json') -Encoding utf8
    $taskTarget = Join-Path $taskRoot 'target\aarch64-linux-android\debug\deps'
    $taskTargetBase = (Split-Path -Parent $taskTarget) + [IO.Path]::DirectorySeparatorChar
    $taskExterns=@{}
    foreach ($taskName in @('localtake_native_core','sha2','serde_json','uuid','ndk_sys')) {
        $taskCandidates=@($taskArtifacts | Where-Object { $_.target.name -eq $taskName } | ForEach-Object filenames | Where-Object { $_.EndsWith('.rlib') -and $_.StartsWith($taskTargetBase,[StringComparison]::OrdinalIgnoreCase) } | Select-Object -Unique)
        if ($taskCandidates.Count -ne 1) { throw "Expected one target rlib: $taskName" }
        $taskExterns[$taskName]=$taskCandidates[0]
    }
    $taskSo=Join-Path $taskStage 'liboriginal_cost_probe.so'
    Copy-Item -LiteralPath (Join-Path (Split-Path -Parent $taskTarget) 'liboriginal_cost_probe.so') -Destination $taskSo
    Invoke-CostTool (Join-Path $taskLlvm 'llvm-strip.exe') @('--strip-unneeded',$taskSo)
    $taskManifest=Join-Path $taskStage 'AndroidManifest.xml'
    @'
<manifest xmlns:android="http://schemas.android.com/apk/res/android" package="org.localtake.originalcost" android:versionCode="1" android:versionName="synthetic-cost-1">
  <uses-sdk android:minSdkVersion="26" android:targetSdkVersion="36"/>
  <application android:debuggable="true" android:hasCode="false" android:extractNativeLibs="true" android:allowBackup="false" android:label="Synthetic original cost" android:theme="@android:style/Theme.Material.Light.NoActionBar">
    <activity android:name="android.app.NativeActivity" android:exported="true">
      <meta-data android:name="android.app.lib_name" android:value="original_cost_probe"/>
      <intent-filter><action android:name="android.intent.action.MAIN"/><category android:name="android.intent.category.LAUNCHER"/></intent-filter>
    </activity>
  </application>
</manifest>
'@ | Set-Content -LiteralPath $taskManifest -Encoding utf8NoBOM
    $taskUnaligned=Join-Path $taskStage 'unaligned.apk'
    Invoke-CostTool (Join-Path $taskTools 'aapt2.exe') @('link','-o',$taskUnaligned,'--manifest',$taskManifest,'-I',$taskJar)
    $taskZip=[IO.Compression.ZipFile]::Open($taskUnaligned,[IO.Compression.ZipArchiveMode]::Update)
    try { [IO.Compression.ZipFileExtensions]::CreateEntryFromFile($taskZip,$taskSo,'lib/arm64-v8a/liboriginal_cost_probe.so',[IO.Compression.CompressionLevel]::NoCompression) | Out-Null } finally { $taskZip.Dispose() }
    $taskAligned=Join-Path $taskStage 'aligned.apk'
    Invoke-CostTool (Join-Path $taskTools 'zipalign.exe') @('-P','16','-f','4',$taskUnaligned,$taskAligned)
    $taskApk=Join-Path $taskStage ('original-cost-'+$Variant+'.apk')
    Invoke-CostTool (Join-Path $taskTools 'apksigner.bat') @('sign','--ks',$taskKey,'--ks-key-alias','androiddebugkey','--ks-pass','pass:android','--key-pass','pass:android','--out',$taskApk,$taskAligned)
    Invoke-CostTool (Join-Path $taskTools 'apksigner.bat') @('verify','--verbose',$taskApk)
    Invoke-CostTool (Join-Path $taskTools 'zipalign.exe') @('-c','-P','16','4',$taskApk)
    $taskSummary=[ordered]@{apk=$taskApk;sha256=(Get-FileHash -LiteralPath $taskApk -Algorithm SHA256).Hash.ToLowerInvariant();variant=$Variant;coreOptLevel=$taskCoreOpt;sha2OptLevel=$taskShaOpt;driverOptLevel=0;allOtherDependenciesUnchanged=$true;profile='dev';profilingFeature=$true;externs=$taskExterns;signedWithExistingDebugKey=$true;abi='arm64-v8a';minimumApi=26;targetApi=36;package='org.localtake.originalcost';sensorOrNetworkPermissions=$false;installed=$false}
    $taskSummary | ConvertTo-Json -Depth 5 | Set-Content -LiteralPath (Join-Path $taskStage 'result.json') -Encoding utf8NoBOM
    $taskSummary | ConvertTo-Json -Depth 5 -Compress
} finally {
    foreach ($taskName in $taskOld.Keys) {
        $taskPrevious=if($null -eq $taskOld[$taskName]){[NullString]::Value}else{$taskOld[$taskName]}
        [Environment]::SetEnvironmentVariable($taskName,$taskPrevious,'Process')
    }
    Pop-Location
}
