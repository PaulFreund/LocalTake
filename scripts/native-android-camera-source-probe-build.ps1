[CmdletBinding()]
param([string]$SdkRoot = $env:ANDROID_HOME,[switch]$OmitNativeCopyForTest)
$ErrorActionPreference = 'Stop'
$taskRoot = Split-Path -Parent $PSScriptRoot
if (-not $SdkRoot) { $SdkRoot = Join-Path $env:LOCALAPPDATA 'Android\Sdk' }
$taskSdk = (Resolve-Path -LiteralPath $SdkRoot).Path
$taskTools = Join-Path $taskSdk 'build-tools\36.0.0'
$taskJar = Join-Path $taskSdk 'platforms\android-36\android.jar'
$taskKey = Join-Path $env:USERPROFILE '.android\debug.keystore'
foreach ($taskFile in @($taskJar,$taskKey)) { if (-not (Test-Path -LiteralPath $taskFile -PathType Leaf)) { throw 'Existing SDK and debug key required; no key is created.' } }
if ([IO.DriveInfo]::new([IO.Path]::GetPathRoot($taskRoot)).AvailableFreeSpace -lt 2GB) { throw 'Less than 2 GiB free before fixture build.' }
$taskSource = Join-Path $taskRoot 'tests\android-camera-source'
$taskStage = Join-Path $taskRoot ('work\android-camera-source-probe-' + [guid]::NewGuid().ToString('N'))
$taskJavaSources = @(Get-ChildItem -LiteralPath $taskSource -Filter '*.java' -File | Sort-Object Name | ForEach-Object FullName)
$taskProduction = @('CameraFrame','NativeCameraCopy','CameraInventory','CameraMailbox','CameraState','CameraOwnership','CameraCoordinates','CameraCapture') | ForEach-Object {Join-Path $taskRoot ('apps\native\android\src\org\localtake\studio\'+$_+'.java')}
$taskInputs = @($PSCommandPath,(Join-Path $taskSource 'AndroidManifest.xml'),(Join-Path $PSScriptRoot 'native-android-camera-copy-build.ps1'),(Join-Path $taskRoot 'apps\native\android\camera_copy.c')) + $taskJavaSources + $taskProduction | ForEach-Object {
    [ordered]@{path=[IO.Path]::GetRelativePath($taskRoot,$_).Replace('\','/');sha256=(Get-FileHash -LiteralPath $_ -Algorithm SHA256).Hash.ToLowerInvariant()}
}
$taskClasses = Join-Path $taskStage 'classes'
$taskDex = Join-Path $taskStage 'dex'
New-Item -ItemType Directory -Path $taskStage,$taskClasses,$taskDex | Out-Null
$taskNativeCopy=$null
if(-not $OmitNativeCopyForTest){
    $taskAbi=Join-Path $taskStage 'lib\arm64-v8a'
    New-Item -ItemType Directory -Path $taskAbi | Out-Null
    $taskNativeCopy=& (Join-Path $PSScriptRoot 'native-android-camera-copy-build.ps1') -OutputDirectory $taskAbi -SdkRoot $taskSdk | ConvertFrom-Json
    if(-not $?){throw 'Native camera fixture library build failed'}
}
function Invoke-DevicesProbeTool([string]$Tool,[string[]]$ToolArgs) {
    & $Tool @ToolArgs
    if ($LASTEXITCODE -ne 0) { throw "Devices fixture build failed: $Tool (exit $LASTEXITCODE)" }
}
Invoke-DevicesProbeTool 'javac' (@('--release','8','-classpath',$taskJar,'-d',$taskClasses) + $taskJavaSources + $taskProduction)
$taskClassFiles = @(Get-ChildItem -LiteralPath $taskClasses -Filter '*.class' -Recurse | ForEach-Object FullName)
Invoke-DevicesProbeTool (Join-Path $taskTools 'd8.bat') (@('--debug','--min-api','26','--lib',$taskJar,'--output',$taskDex)+$taskClassFiles)
$taskUnsigned = Join-Path $taskStage 'unaligned.apk'
Invoke-DevicesProbeTool (Join-Path $taskTools 'aapt2.exe') @('link','-o',$taskUnsigned,'--manifest',(Join-Path $taskSource 'AndroidManifest.xml'),'-I',$taskJar)
$taskZip = [IO.Compression.ZipFile]::Open($taskUnsigned,[IO.Compression.ZipArchiveMode]::Update)
try {
    [IO.Compression.ZipFileExtensions]::CreateEntryFromFile($taskZip,(Join-Path $taskDex 'classes.dex'),'classes.dex',[IO.Compression.CompressionLevel]::Optimal) | Out-Null
    if($taskNativeCopy){[IO.Compression.ZipFileExtensions]::CreateEntryFromFile($taskZip,$taskNativeCopy.library,'lib/arm64-v8a/liblocaltake_camera_copy.so',[IO.Compression.CompressionLevel]::NoCompression)|Out-Null}
}
finally { $taskZip.Dispose() }
$taskAligned = Join-Path $taskStage 'aligned.apk'
$taskApk = Join-Path $taskStage 'localtake-camera-source-probe.apk'
Invoke-DevicesProbeTool (Join-Path $taskTools 'zipalign.exe') @('-P','16','-f','4',$taskUnsigned,$taskAligned)
Invoke-DevicesProbeTool (Join-Path $taskTools 'apksigner.bat') @('sign','--ks',$taskKey,'--ks-key-alias','androiddebugkey','--ks-pass','pass:android','--key-pass','pass:android','--out',$taskApk,$taskAligned)
Invoke-DevicesProbeTool (Join-Path $taskTools 'apksigner.bat') @('verify','--verbose',$taskApk)
$taskResult = [ordered]@{apk=$taskApk;sha256=(Get-FileHash -LiteralPath $taskApk -Algorithm SHA256).Hash.ToLowerInvariant();bytes=(Get-Item -LiteralPath $taskApk).Length;installed=$false;testOnly=$true;inputs=$taskInputs;cameraPermissionRequired=$true;sharedProductionCameraOwner=$true;rawMediaSaved=$false}
$taskResult['nativeCameraCopy']=$taskNativeCopy
$taskResult['nativeCopyOmittedForTest']=[bool]$OmitNativeCopyForTest
$taskResult | ConvertTo-Json -Depth 6 | Set-Content -LiteralPath (Join-Path $taskStage 'result.json') -Encoding utf8NoBOM
$taskResult | ConvertTo-Json -Depth 6 -Compress
