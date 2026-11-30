[CmdletBinding()]
param([string]$SdkRoot = $env:ANDROID_HOME)
$ErrorActionPreference = 'Stop'
$taskRoot = Split-Path -Parent $PSScriptRoot
if (-not $SdkRoot) { $SdkRoot = Join-Path $env:LOCALAPPDATA 'Android\Sdk' }
$taskSdk = (Resolve-Path -LiteralPath $SdkRoot).Path
$taskTools = Join-Path $taskSdk 'build-tools\36.0.0'
$taskJar = Join-Path $taskSdk 'platforms\android-36\android.jar'
$taskClang = Join-Path $taskSdk 'ndk\30.0.16248370\toolchains\llvm\prebuilt\windows-x86_64\bin\aarch64-linux-android26-clang++.cmd'
$taskKey = Join-Path $env:USERPROFILE '.android\debug.keystore'
foreach ($taskFile in @($taskJar, $taskClang, $taskKey)) {
    if (-not (Test-Path -LiteralPath $taskFile -PathType Leaf)) { throw "Existing clock-probe build prerequisite missing: $taskFile" }
}
$taskSource = Join-Path $taskRoot 'tests\android-audio-clock'
$taskStage = Join-Path $taskRoot ('work\android-clock-probe-' + [guid]::NewGuid().ToString('N'))
$taskInputs = @(
    $PSCommandPath,
    (Join-Path $taskSource 'AndroidManifest.xml'),
    (Join-Path $taskSource 'native\clock_probe.cpp'),
    (Join-Path $taskSource 'src\org\localtake\clockprobe\ClockProbeActivity.java')
) | ForEach-Object {
    [ordered]@{path=[IO.Path]::GetRelativePath($taskRoot, $_).Replace('\', '/');sha256=(Get-FileHash -LiteralPath $_ -Algorithm SHA256).Hash.ToLowerInvariant()}
}
$taskClasses = Join-Path $taskStage 'classes'
$taskDex = Join-Path $taskStage 'dex'
New-Item -ItemType Directory -Path $taskStage, $taskClasses, $taskDex | Out-Null
function Invoke-ClockTool([string]$Tool, [string[]]$ToolArgs) {
    & $Tool @ToolArgs
    if ($LASTEXITCODE -ne 0) { throw "Clock probe build failed: $Tool (exit $LASTEXITCODE)" }
}
$taskLibrary = Join-Path $taskStage 'libclockprobe.so'
Invoke-ClockTool $taskClang @('-std=c++17', '-shared', '-fPIC', '-O2', '-g0', '-fno-exceptions', '-fno-rtti', '-fvisibility=hidden', '-nostdlib++', '-Wl,--no-undefined', '-Wl,-z,max-page-size=16384', '-Wl,-soname,libclockprobe.so', (Join-Path $taskSource 'native\clock_probe.cpp'), '-laaudio', '-o', $taskLibrary)
Invoke-ClockTool 'javac' @('--release', '8', '-classpath', $taskJar, '-d', $taskClasses, (Join-Path $taskSource 'src\org\localtake\clockprobe\ClockProbeActivity.java'))
$taskClassFiles = @(Get-ChildItem -LiteralPath $taskClasses -Filter '*.class' -Recurse | ForEach-Object FullName)
Invoke-ClockTool (Join-Path $taskTools 'd8.bat') (@('--debug', '--min-api', '26', '--lib', $taskJar, '--output', $taskDex) + $taskClassFiles)
$taskUnsigned = Join-Path $taskStage 'unaligned.apk'
Invoke-ClockTool (Join-Path $taskTools 'aapt2.exe') @('link', '-o', $taskUnsigned, '--manifest', (Join-Path $taskSource 'AndroidManifest.xml'), '-I', $taskJar)
$taskZip = [IO.Compression.ZipFile]::Open($taskUnsigned, [IO.Compression.ZipArchiveMode]::Update)
try {
    [IO.Compression.ZipFileExtensions]::CreateEntryFromFile($taskZip, (Join-Path $taskDex 'classes.dex'), 'classes.dex', [IO.Compression.CompressionLevel]::Optimal) | Out-Null
    [IO.Compression.ZipFileExtensions]::CreateEntryFromFile($taskZip, $taskLibrary, 'lib/arm64-v8a/libclockprobe.so', [IO.Compression.CompressionLevel]::NoCompression) | Out-Null
} finally { $taskZip.Dispose() }
$taskAligned = Join-Path $taskStage 'aligned.apk'
$taskApk = Join-Path $taskStage 'localtake-clock-probe.apk'
Invoke-ClockTool (Join-Path $taskTools 'zipalign.exe') @('-P', '16', '-f', '4', $taskUnsigned, $taskAligned)
Invoke-ClockTool (Join-Path $taskTools 'apksigner.bat') @('sign', '--ks', $taskKey, '--ks-key-alias', 'androiddebugkey', '--ks-pass', 'pass:android', '--key-pass', 'pass:android', '--out', $taskApk, $taskAligned)
Invoke-ClockTool (Join-Path $taskTools 'apksigner.bat') @('verify', '--verbose', $taskApk)
Invoke-ClockTool (Join-Path $taskTools 'zipalign.exe') @('-c', '-P', '16', '4', $taskApk)
foreach ($taskInput in $taskInputs) {
    if ((Get-FileHash -LiteralPath (Join-Path $taskRoot $taskInput.path) -Algorithm SHA256).Hash.ToLowerInvariant() -ne $taskInput.sha256) { throw 'Clock probe input changed during build.' }
}
$taskInputs | ConvertTo-Json | Set-Content -LiteralPath (Join-Path $taskStage 'source-inputs.json') -Encoding utf8NoBOM
$taskResult = [ordered]@{apk=$taskApk;sha256=(Get-FileHash -LiteralPath $taskApk -Algorithm SHA256).Hash.ToLowerInvariant();bytes=(Get-Item -LiteralPath $taskApk).Length;installed=$false;testOnly=$true;abi='arm64-v8a';minimumApi=26;targetApi=36;signedWithExistingDebugKey=$true}
$taskResult | ConvertTo-Json | Set-Content -LiteralPath (Join-Path $taskStage 'result.json') -Encoding utf8NoBOM
$taskResult | ConvertTo-Json -Compress
