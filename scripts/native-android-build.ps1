[CmdletBinding()]
param(
    [string]$SdkRoot = $env:ANDROID_HOME,
    [switch]$SignDebug,
    [switch]$Release,
    [int]$VersionCode,
    [int]$PreviousVersionCode = 1,
    [string]$VersionName,
    [string]$ReleaseKeyStore,
    [string]$ReleaseKeyAlias,
    [string]$ExpectedSignerSha256,
    [switch]$CameraJniProbe,
    [switch]$VideoEncoderProbe,
    [switch]$VideoSourceProbe,
    [switch]$Camera2SourceProbe,
    # Normal Slint entry point with separate private data for document tests.
    [switch]$DocumentOwnerProbe,
    # Emulator-only full Rust Camera2 diagnostic; normal clients remain ARM64.
    [switch]$DiagnosticX86_64,
    # Optimize the target client runtime, including UI/JNI dependencies. Host
    # build tools stay at opt0; dev assertions/overflow checks/unwind remain.
    [switch]$OptimizeNative = $true
)
$ErrorActionPreference = 'Stop'
if (([int][bool]$CameraJniProbe+[int][bool]$VideoEncoderProbe+[int][bool]$VideoSourceProbe+[int][bool]$Camera2SourceProbe+[int][bool]$DocumentOwnerProbe) -gt 1) { throw 'Choose one isolated fixture.' }
if ($DiagnosticX86_64 -and -not $Camera2SourceProbe) { throw 'DiagnosticX86_64 requires the isolated Camera2SourceProbe.' }
if ($Release) {
    if ($SignDebug -or $CameraJniProbe -or $VideoEncoderProbe -or $VideoSourceProbe -or $Camera2SourceProbe -or $DocumentOwnerProbe) {
        throw 'Release requires the regular app and its configured release signer.'
    }
    if ($PreviousVersionCode -lt 1 -or $VersionCode -le $PreviousVersionCode -or $VersionCode -gt 2100000000 -or $VersionName -notmatch '^[0-9][0-9A-Za-z._-]{0,63}$') {
        throw 'Set the release version name and a version code greater than the last distribution.'
    }
    if (-not $ReleaseKeyStore -or -not $ReleaseKeyAlias -or $ExpectedSignerSha256 -notmatch '^[a-fA-F0-9]{64}$' -or
        -not $env:LOCALTAKE_APK_STORE_PASSWORD -or -not $env:LOCALTAKE_APK_KEY_PASSWORD) {
        throw 'Supply the release keystore, alias, expected signer SHA-256 and signing passwords through the environment.'
    }
    $ReleaseKeyStore = (Resolve-Path -LiteralPath $ReleaseKeyStore).Path
}
if (-not $IsWindows) { throw 'This helper uses the Windows NDK; use the equivalent SDK/NDK tools on other build hosts.' }
if (-not $SdkRoot) { $SdkRoot = Join-Path $env:LOCALAPPDATA 'Android\Sdk' }
$taskRoot = Split-Path -Parent $PSScriptRoot
if ([IO.DriveInfo]::new([IO.Path]::GetPathRoot($taskRoot)).AvailableFreeSpace -lt 2GB) {
    throw 'Less than 2 GiB free before Android build.'
}
$taskSdk = (Resolve-Path -LiteralPath $SdkRoot).Path
$taskNdk = Join-Path $taskSdk 'ndk\30.0.16248370'
$taskLlvm = Join-Path $taskNdk 'toolchains\llvm\prebuilt\windows-x86_64\bin'
$taskTools = Join-Path $taskSdk 'build-tools\36.0.0'
$taskAndroidJar = Join-Path $taskSdk 'platforms\android-36\android.jar'
$taskDebugKey = Join-Path $env:USERPROFILE '.android\debug.keystore'
$taskTarget = if ($DiagnosticX86_64) { 'x86_64-linux-android' } else { 'aarch64-linux-android' }
$taskTargetEnv = $taskTarget.Replace('-', '_')
$taskAndroidAbi = if ($DiagnosticX86_64) { 'x86_64' } else { 'arm64-v8a' }
$taskToolchain = if ($DiagnosticX86_64) { 'tests\android-camera2-source\x86_64.toolchain.cmake' } else { 'apps\native\android\android.toolchain.cmake' }
$taskApkStem = if ($DiagnosticX86_64) { 'localtake-camera2-source-x86_64' } else { 'localtake-native-arm64' }
if ($DocumentOwnerProbe) { $taskApkStem = 'localtake-document-owner-arm64' }
foreach ($taskFile in @(
    (Join-Path $taskLlvm 'clang.exe'), (Join-Path $taskLlvm 'llvm-readelf.exe'),
    (Join-Path $taskLlvm ($taskTarget + '26-clang.cmd')),
    (Join-Path $taskLlvm ($taskTarget + '26-clang++.cmd')),
    (Join-Path $taskTools 'aapt2.exe'), (Join-Path $taskTools 'zipalign.exe'),
    (Join-Path $taskTools 'd8.bat'),
    $taskAndroidJar
)) { if (-not (Test-Path -LiteralPath $taskFile -PathType Leaf)) { throw "Android build prerequisite missing: $taskFile" } }
if ($SignDebug -and -not (Test-Path -LiteralPath $taskDebugKey -PathType Leaf)) {
    throw 'SignDebug requires the existing standard Android debug keystore. This helper does not create or replace signing keys.'
}
$taskOld = @{}
$taskSet = @{
    ANDROID_HOME = $taskSdk
    ANDROID_NDK_ROOT = $taskNdk
    # Select the target-specific CMake adapter below instead of the codec's
    # global ANDROID_PLATFORM convention (also consumed by Slint's Java build).
    ANDROID_NDK_HOME = $null
    ANDROID_NDK = $taskNdk
    ANDROID_JAR = $taskAndroidJar
    CMAKE_GENERATOR = 'Ninja'
    CMAKE_BUILD_PARALLEL_LEVEL = '2'
    CARGO_BUILD_JOBS = '2'
    CARGO_INCREMENTAL = '0'
    CARGO_PROFILE_DEV_DEBUG = '0'
    CARGO_PROFILE_DEV_DEBUG_ASSERTIONS = 'true'
    CARGO_PROFILE_DEV_OVERFLOW_CHECKS = 'true'
    CARGO_ENCODED_RUSTFLAGS = ('-C' + [char]31 + 'link-arg=-Wl,-z,max-page-size=16384')
    PATH = ($taskLlvm + ';' + $env:PATH)
}
$taskSet["CC_$taskTargetEnv"] = Join-Path $taskLlvm ($taskTarget + '26-clang.cmd')
$taskSet["CXX_$taskTargetEnv"] = Join-Path $taskLlvm ($taskTarget + '26-clang++.cmd')
$taskSet["AR_$taskTargetEnv"] = Join-Path $taskLlvm 'llvm-ar.exe'
$taskSet['CARGO_TARGET_' + $taskTargetEnv.ToUpperInvariant() + '_LINKER'] = Join-Path $taskLlvm ($taskTarget + '26-clang.cmd')
$taskSet["CMAKE_TOOLCHAIN_FILE_$taskTargetEnv"] = Join-Path $taskRoot $taskToolchain
$taskVsWhere = Join-Path ${env:ProgramFiles(x86)} 'Microsoft Visual Studio\Installer\vswhere.exe'
if (Test-Path -LiteralPath $taskVsWhere) {
    $taskVs = & $taskVsWhere -latest -products '*' -requires Microsoft.VisualStudio.Component.VC.Tools.x86.x64 -property installationPath
    if ($taskVs) {
        $taskCmake = Join-Path $taskVs 'Common7\IDE\CommonExtensions\Microsoft\CMake'
        $taskSet.PATH = (Join-Path $taskCmake 'Ninja') + ';' + (Join-Path $taskCmake 'CMake\bin') + ';' + $taskSet.PATH
    }
}
function Invoke-AndroidTool([string]$Tool, [string[]]$ToolArgs) {
    & $Tool @ToolArgs
    if ($LASTEXITCODE -ne 0) { throw "Android build tool failed: $Tool (exit $LASTEXITCODE)" }
}
Push-Location -LiteralPath $taskRoot
try {
    foreach ($taskName in $taskSet.Keys) {
        $taskOld[$taskName] = [Environment]::GetEnvironmentVariable($taskName, 'Process')
        $taskNext = if ($null -eq $taskSet[$taskName]) { [NullString]::Value } else { $taskSet[$taskName] }
        [Environment]::SetEnvironmentVariable($taskName, $taskNext, 'Process')
    }
    foreach ($taskCommand in @('cargo', 'cmake', 'ninja', 'javac')) {
        if (-not (Get-Command $taskCommand -CommandType Application -ErrorAction SilentlyContinue)) { throw "Android build requires $taskCommand in PATH." }
    }
    $taskStage = Join-Path $taskRoot ('work\android-build-' + [guid]::NewGuid().ToString('N'))
    New-Item -ItemType Directory -Path $taskStage | Out-Null
    # Scope all profile changes to this Android invocation; do not edit the
    # workspace manifests, desktop profiles, or host build-tool optimization.
    # Only the Android cdylib is selected: desktop examples and main are not Android entry points.
    $taskCargoEvents = Join-Path $taskStage 'cargo-build.jsonl'
    $taskCargoArgs = @('build', '-p', 'localtake-native', '--lib', '--target', $taskTarget, '--locked', '--offline', '--config', 'profile.dev.package.sha2.opt-level=3', '--message-format=json-render-diagnostics')
    $taskProfile = if ($Release) { 'release' } else { 'debug' }
    $taskDebugAssertions = -not $Release
    if ($Release) {
        $taskCargoArgs += @('--release', '--config', 'profile.release.opt-level=3',
            '--config', 'profile.release.panic="unwind"', '--config', 'profile.release.overflow-checks=true')
    } elseif ($OptimizeNative) {
        $taskCargoArgs += @('--config', 'profile.dev.opt-level=3', '--config', 'profile.dev.build-override.opt-level=0')
    }
    if ($CameraJniProbe) { $taskCargoArgs += @('--features','android-camera-jni-probe') }
    if ($VideoEncoderProbe) { $taskCargoArgs += @('--features','android-video-encoder-probe') }
    if ($VideoSourceProbe) { $taskCargoArgs += @('--features','android-video-source-probe') }
    if ($Camera2SourceProbe) { $taskCargoArgs += @('--features','android-camera2-source-probe') }
    Invoke-AndroidTool 'cargo' $taskCargoArgs |
        Set-Content -LiteralPath $taskCargoEvents -Encoding utf8NoBOM
    $taskCargoMessages = @(Get-Content -LiteralPath $taskCargoEvents | ConvertFrom-Json)
    $taskNativeArtifacts = @($taskCargoMessages | Where-Object {
        $_.reason -eq 'compiler-artifact' -and $_.target.name -eq 'localtake_native' -and $_.target.kind -contains 'cdylib' -and -not $_.profile.test
    })
    $taskExpectedOpt = if ($Release -or $OptimizeNative) { '3' } else { '0' }
    if ($taskNativeArtifacts.Count -ne 1 -or $taskNativeArtifacts[0].profile.opt_level -ne $taskExpectedOpt -or
        $taskNativeArtifacts[0].profile.debug_assertions -ne $taskDebugAssertions -or -not $taskNativeArtifacts[0].profile.overflow_checks) {
        throw 'Native Cargo artifact does not match the requested optimization and checks.'
    }
    $taskNativeProfile = $taskNativeArtifacts[0].profile
    $taskRuntimePrefix = [IO.Path]::GetFullPath((Join-Path $taskRoot ('target\' + $taskTarget + '\' + $taskProfile))) + [IO.Path]::DirectorySeparatorChar
    $taskCriticalRuntimeNames = @('localtake_native_core', 'i_slint_core', 'jni', 'i_slint_renderer_skia', 'i_slint_backend_android_activity')
    $taskRuntimeProfiles = @($taskCargoMessages | Where-Object {
        $_.reason -eq 'compiler-artifact' -and $_.target.name -in $taskCriticalRuntimeNames -and
        @($_.filenames | Where-Object { [IO.Path]::GetFullPath($_).StartsWith($taskRuntimePrefix, [StringComparison]::OrdinalIgnoreCase) }).Count -gt 0
    } | ForEach-Object {
        [pscustomobject]@{ name=$_.target.name; optLevel=$_.profile.opt_level; debugAssertions=$_.profile.debug_assertions; overflowChecks=$_.profile.overflow_checks; test=$_.profile.test }
    })
    foreach ($taskRuntimeName in $taskCriticalRuntimeNames) {
        $taskMatches = @($taskRuntimeProfiles | Where-Object { $_.name -eq $taskRuntimeName })
        if ($taskMatches.Count -eq 0 -or @($taskMatches | Where-Object {
            $_.optLevel -ne $taskExpectedOpt -or $_.debugAssertions -ne $taskDebugAssertions -or -not $_.overflowChecks -or $_.test
        }).Count -gt 0) { throw ('Client runtime profile not confirmed: ' + $taskRuntimeName) }
    }
    $taskLibrary = Join-Path $taskRoot ('target\' + $taskTarget + '\' + $taskProfile + '\liblocaltake_native.so')
    $taskAbi = Join-Path $taskStage ('lib\' + $taskAndroidAbi)
    New-Item -ItemType Directory -Path $taskAbi -Force | Out-Null
    $taskCameraCopy = & (Join-Path $PSScriptRoot 'native-android-camera-copy-build.ps1') -OutputDirectory $taskAbi -SdkRoot $taskSdk -CameraColorProbe:$Camera2SourceProbe -DiagnosticX86_64:$DiagnosticX86_64 | ConvertFrom-Json
    if (-not $?) { throw 'Native camera copy build failed' }
    Copy-Item -LiteralPath $taskLibrary -Destination $taskAbi
    $taskDynamic = Invoke-AndroidTool (Join-Path $taskLlvm 'llvm-readelf.exe') @('-d', $taskLibrary)
    $taskNeeded = @($taskDynamic | Select-String -Pattern '\(NEEDED\).*\[([^\]]+)\]' -AllMatches | ForEach-Object { $_.Matches.Groups[1].Value })
    $taskSystemLibraries = @('libc.so', 'libdl.so', 'libm.so', 'liblog.so', 'libandroid.so', 'libaaudio.so', 'libEGL.so', 'libGLESv2.so', 'libGLESv3.so', 'libvulkan.so')
    foreach ($taskNeededLibrary in $taskNeeded) {
        if ($taskNeededLibrary -eq 'libc++_shared.so') {
            Copy-Item -LiteralPath (Join-Path $taskNdk ('toolchains\llvm\prebuilt\windows-x86_64\sysroot\usr\lib\' + $taskTarget + '\libc++_shared.so')) -Destination $taskAbi
        } elseif ($taskNeededLibrary -notin $taskSystemLibraries) {
            throw "Android library has an unpackaged dependency: $taskNeededLibrary"
        }
    }
    Get-ChildItem -LiteralPath $taskAbi -Filter '*.so' | ForEach-Object {
        Invoke-AndroidTool (Join-Path $taskLlvm 'llvm-strip.exe') @('--strip-unneeded', $_.FullName)
    }
    $taskResources = Join-Path $taskStage 'resources.zip'
    Invoke-AndroidTool (Join-Path $taskTools 'aapt2.exe') @('compile', '--dir', (Join-Path $taskRoot 'apps\native\android\res'), '-o', $taskResources)
    $taskClasses = Join-Path $taskStage 'classes'
    $taskDex = Join-Path $taskStage 'dex'
    New-Item -ItemType Directory -Path $taskClasses, $taskDex | Out-Null
    $taskJavaSources = @(Get-ChildItem -LiteralPath (Join-Path $taskRoot 'apps\native\android\src') -Filter '*.java' -File -Recurse | Sort-Object FullName | ForEach-Object FullName)
    $taskManifest = Join-Path $taskRoot 'apps\native\android\AndroidManifest.xml'
    if ($DocumentOwnerProbe) {
        # Keep the normal Java classes, resources and native entry point. Only
        # application identity/label/testOnly differ from the product manifest.
        $taskManifest = Join-Path $taskRoot 'tests\android-document-owner\AndroidManifest.xml'
    }
    if ($CameraJniProbe) {
        $taskJavaSources = @('CameraFrame','NativeCameraCopy','CameraInventory','CameraMailbox','CameraState','CameraOwnership','CameraCoordinates','CameraCapture') | ForEach-Object { Join-Path $taskRoot ('apps\native\android\src\org\localtake\studio\'+$_+'.java') }
        $taskJavaSources += Join-Path $taskRoot 'tests\android-camera-jni\CameraJniProbe.java'
        $taskManifest = Join-Path $taskRoot 'tests\android-camera-jni\AndroidManifest.xml'
    }
    if ($VideoEncoderProbe) {
        $taskJavaSources = @(Join-Path $taskRoot 'apps\native\android\src\org\localtake\studio\VideoEncoder.java')
        $taskJavaSources += @('EncoderProbe','DecoderCheck') | ForEach-Object { Join-Path $taskRoot ('tests\android-video-encoder\'+$_+'.java') }
        $taskManifest = Join-Path $taskRoot 'tests\android-video-encoder\AndroidManifest.xml'
    }
    if ($VideoSourceProbe) {
        $taskJavaSources = @('CameraMailbox','CameraFrame','NativeCameraCopy','CameraOwnership','VideoEncoder') | ForEach-Object { Join-Path $taskRoot ('apps\native\android\src\org\localtake\studio\'+$_+'.java') }
        $taskJavaSources += @('SourceProbe','CameraCapture') | ForEach-Object { Join-Path $taskRoot ('tests\android-video-source\'+$_+'.java') }
        $taskJavaSources += Join-Path $taskRoot 'tests\android-video-encoder\DecoderCheck.java'
        $taskManifest = Join-Path $taskRoot 'tests\android-video-source\AndroidManifest.xml'
    }
    if ($Camera2SourceProbe) {
        $taskJavaSources = @('CameraFrame','NativeCameraCopy','CameraInventory','CameraMailbox','CameraState','CameraOwnership','CameraCoordinates','CameraCapture') | ForEach-Object { Join-Path $taskRoot ('apps\native\android\src\org\localtake\studio\'+$_+'.java') }
        $taskJavaSources += Join-Path $taskRoot 'tests\android-camera2-source\Camera2SourceProbe.java'
        $taskManifest = Join-Path $taskRoot 'tests\android-camera2-source\AndroidManifest.xml'
    }
    $taskJavaDebug = if ($Release) { '-g:none' } else { '-g' }
    $taskDexMode = if ($Release) { '--release' } else { '--debug' }
    Invoke-AndroidTool 'javac' (@('--release', '8', $taskJavaDebug, '-classpath', $taskAndroidJar, '-d', $taskClasses) + $taskJavaSources)
    $taskClassFiles = @(Get-ChildItem -LiteralPath $taskClasses -Filter '*.class' -File -Recurse | Sort-Object FullName | ForEach-Object FullName)
    Invoke-AndroidTool (Join-Path $taskTools 'd8.bat') (@($taskDexMode, '--min-api', '26', '--lib', $taskAndroidJar, '--output', $taskDex) + $taskClassFiles)
    $taskUnsigned = Join-Path $taskStage 'unaligned.apk'
    $taskLink = @('link', '-o', $taskUnsigned, '--manifest', $taskManifest, '-I', $taskAndroidJar)
    if ($Release) { $taskLink += @('--version-code', "$VersionCode", '--version-name', $VersionName, '--replace-version') }
    else { $taskLink += '--debug-mode' }
    Invoke-AndroidTool (Join-Path $taskTools 'aapt2.exe') ($taskLink + $taskResources)
    $taskZip = [System.IO.Compression.ZipFile]::Open($taskUnsigned, [System.IO.Compression.ZipArchiveMode]::Update)
    try {
        [System.IO.Compression.ZipFileExtensions]::CreateEntryFromFile($taskZip, (Join-Path $taskDex 'classes.dex'), 'classes.dex', [System.IO.Compression.CompressionLevel]::Optimal) | Out-Null
        foreach ($taskSo in (Get-ChildItem -LiteralPath $taskAbi -Filter '*.so')) {
            [System.IO.Compression.ZipFileExtensions]::CreateEntryFromFile($taskZip, $taskSo.FullName, ('lib/' + $taskAndroidAbi + '/' + $taskSo.Name), [System.IO.Compression.CompressionLevel]::NoCompression) | Out-Null
        }
    } finally { $taskZip.Dispose() }
    $taskApk = Join-Path $taskStage ($taskApkStem + '-unsigned.apk')
    Invoke-AndroidTool (Join-Path $taskTools 'zipalign.exe') @('-P', '16', '-f', '4', $taskUnsigned, $taskApk)
    if ($Release) {
        $taskSigned = Join-Path $taskStage ($taskApkStem + '-release.apk')
        $taskSigner = Join-Path $taskTools 'apksigner.bat'
        Invoke-AndroidTool $taskSigner @('sign', '--ks', $ReleaseKeyStore, '--ks-key-alias', $ReleaseKeyAlias, '--ks-pass', 'env:LOCALTAKE_APK_STORE_PASSWORD', '--key-pass', 'env:LOCALTAKE_APK_KEY_PASSWORD', '--out', $taskSigned, $taskApk)
        $taskCertificates = @(Invoke-AndroidTool $taskSigner @('verify', '--verbose', '--print-certs', $taskSigned) |
            Select-String '^Signer #\d+ certificate SHA-256 digest: ([a-fA-F0-9]{64})$')
        if ($taskCertificates.Count -ne 1 -or $taskCertificates[0].Matches[0].Groups[1].Value -ne $ExpectedSignerSha256) {
            throw 'APK signer does not match the intended release certificate.'
        }
        $taskBadging = Invoke-AndroidTool (Join-Path $taskTools 'aapt2.exe') @('dump', 'badging', $taskSigned)
        if ($taskBadging -match '^application-debuggable' -or -not ($taskBadging -match "versionCode='$VersionCode'")) {
            throw 'APK debug or version settings do not match the requested release.'
        }
        $taskApk = $taskSigned
    } elseif ($SignDebug) {
        $taskSigned = Join-Path $taskStage ($taskApkStem + '-debug.apk')
        Invoke-AndroidTool (Join-Path $taskTools 'apksigner.bat') @('sign', '--ks', $taskDebugKey, '--ks-key-alias', 'androiddebugkey', '--ks-pass', 'pass:android', '--key-pass', 'pass:android', '--out', $taskSigned, $taskApk)
        Invoke-AndroidTool (Join-Path $taskTools 'apksigner.bat') @('verify', '--verbose', $taskSigned)
        $taskApk = $taskSigned
    }
    Invoke-AndroidTool (Join-Path $taskTools 'zipalign.exe') @('-c', '-P', '16', '4', $taskApk)
    $taskSummary = [ordered]@{ apk = $taskApk; sha256 = (Get-FileHash -LiteralPath $taskApk -Algorithm SHA256).Hash.ToLowerInvariant(); signedWithExistingDebugKey = [bool]$SignDebug; abi = $taskAndroidAbi; minimumApi = 26; targetApi = 36; ndk = '30.0.16248370'; sha2DebugOptLevel = 3; cargoBuildEvents = $taskCargoEvents; installed = $false }
    $taskSummary['rustTarget'] = $taskTarget
    $taskSummary['release'] = [bool]$Release
    if ($Release) {
        $taskSummary['versionCode'] = $VersionCode
        $taskSummary['signerSha256'] = $ExpectedSignerSha256.ToLowerInvariant()
    }
    $taskSummary['diagnosticX86_64'] = [bool]$DiagnosticX86_64
    $taskSummary['optimizeNativeRequested'] = [bool]$OptimizeNative
    $taskSummary['nativeCargoProfile'] = $taskNativeProfile
    $taskSummary['runtimeOptimizationScope'] = if ($OptimizeNative) { 'client-runtime' } else { 'sha2-only' }
    $taskSummary['criticalRuntimeProfiles'] = $taskRuntimeProfiles
    $taskSummary['nativeCameraCopy'] = $taskCameraCopy
    $taskSummary['cameraJniProbe'] = [bool]$CameraJniProbe
    $taskSummary['videoEncoderProbe'] = [bool]$VideoEncoderProbe
    $taskSummary['videoSourceProbe'] = [bool]$VideoSourceProbe
    $taskSummary['camera2SourceProbe'] = [bool]$Camera2SourceProbe
    $taskSummary['documentOwnerProbe'] = [bool]$DocumentOwnerProbe
    if ((Get-FileHash -LiteralPath $taskCameraCopy.library -Algorithm SHA256).Hash.ToLowerInvariant() -ne $taskCameraCopy.sha256) { throw 'Native camera copy bytes changed during packaging' }
    $taskSummary | ConvertTo-Json -Depth 6 | Set-Content -LiteralPath (Join-Path $taskStage 'result.json') -Encoding utf8NoBOM
    $taskSummary | ConvertTo-Json -Depth 6 -Compress
} finally {
    foreach ($taskName in $taskOld.Keys) {
        $taskPrevious = if ($null -eq $taskOld[$taskName]) { [NullString]::Value } else { $taskOld[$taskName] }
        [Environment]::SetEnvironmentVariable($taskName, $taskPrevious, 'Process')
    }
    Pop-Location
}
