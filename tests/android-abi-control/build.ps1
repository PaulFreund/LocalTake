$ErrorActionPreference='Stop'
$taskRoot=(Resolve-Path -LiteralPath (Join-Path $PSScriptRoot '../..')).Path
if([IO.DriveInfo]::new([IO.Path]::GetPathRoot($taskRoot)).AvailableFreeSpace -lt 2GB){throw 'Less than 2 GiB'}
$taskSdk=Join-Path $env:LOCALAPPDATA 'Android/Sdk'
$taskTools=Join-Path $taskSdk 'build-tools/36.0.0'
$taskLlvm=Join-Path $taskSdk 'ndk/30.0.16248370/toolchains/llvm/prebuilt/windows-x86_64/bin'
$taskJar=Join-Path $taskSdk 'platforms/android-36/android.jar'
$taskJdk='C:/Program Files/Microsoft/jdk-25.0.4.101-hotspot'
$taskKey=Join-Path $env:USERPROFILE '.android/debug.keystore'
if((Get-FileHash -LiteralPath $taskKey -Algorithm SHA256).Hash.ToLowerInvariant() -ne '99b534ef8fa488222fbc687dc28f6d0e09969d9f6f089242fe2edffaaef2fbdb'){throw 'Existing debug key changed'}
$taskStage=Join-Path $taskRoot ('work/android-abi-build-'+[Guid]::NewGuid().ToString('N'))
New-Item -ItemType Directory -Path $taskStage | Out-Null
$taskClasses=Join-Path $taskStage 'classes';$taskDex=Join-Path $taskStage 'dex';$taskAssets=Join-Path $taskStage 'assets'
New-Item -ItemType Directory -Path $taskClasses,$taskDex,$taskAssets | Out-Null
$taskReference=Get-Content -LiteralPath (Join-Path $taskRoot 'work/task155-camera2-abi-reference.json') -Raw | ConvertFrom-Json
foreach($taskFile in $taskReference.files){if((Get-FileHash -LiteralPath $taskFile.path -Algorithm SHA256).Hash.ToLowerInvariant() -ne $taskFile.sha256){throw 'Reference asset changed'};Copy-Item -LiteralPath $taskFile.path -Destination $taskAssets}
$taskJava=@('CameraFrame','NativeCameraCopy')|ForEach-Object{Join-Path $taskRoot ('apps/native/android/src/org/localtake/studio/'+$_+'.java')}
$taskJava+=Join-Path $PSScriptRoot 'Camera2SourceProbe.java'
function Invoke-AbiTool([string]$Tool,[string[]]$Arguments){& $Tool @Arguments;if($LASTEXITCODE -ne 0){throw "Tool failed: $Tool"}}
$taskPath=[Environment]::GetEnvironmentVariable('PATH','Process');$taskJavaHome=[Environment]::GetEnvironmentVariable('JAVA_HOME','Process')
try{
    $env:PATH=(Join-Path $taskJdk 'bin')+';'+$env:PATH;$env:JAVA_HOME=$taskJdk
    Invoke-AbiTool (Join-Path $taskJdk 'bin/javac.exe') (@('--release','8','-g','-classpath',$taskJar,'-d',$taskClasses)+$taskJava)
    $taskClassFiles=@(Get-ChildItem -LiteralPath $taskClasses -Filter '*.class' -Recurse -File|Sort-Object FullName|ForEach-Object FullName)
    Invoke-AbiTool (Join-Path $taskTools 'd8.bat') (@('--debug','--min-api','26','--lib',$taskJar,'--output',$taskDex)+$taskClassFiles)
    $taskBuilds=@();$taskArm=$null
    foreach($taskAbiName in @('arm64-v8a','x86_64')){
        $taskAbiStage=Join-Path $taskStage $taskAbiName;$taskLibDir=Join-Path $taskAbiStage ('lib/'+$taskAbiName)
        New-Item -ItemType Directory -Path $taskLibDir | Out-Null
        if($taskAbiName -eq 'arm64-v8a'){
            $taskArm=& (Join-Path $taskRoot 'scripts/native-android-camera-copy-build.ps1') -OutputDirectory $taskLibDir -SdkRoot $taskSdk -CameraColorProbe | ConvertFrom-Json
            if(-not $?){throw 'ARM64 helper failed'};$taskNative=$taskArm
        }else{
            $taskFlags=@($taskArm.flags | ForEach-Object {if($_ -eq '--target=aarch64-linux-android26'){'--target=x86_64-linux-android26'}else{$_}})
            $taskLib=Join-Path $taskLibDir 'liblocaltake_camera_copy.so'
            Invoke-AbiTool (Join-Path $taskLlvm 'clang.exe') ($taskFlags+@((Join-Path $taskRoot 'apps/native/android/camera_copy.c'),'-o',$taskLib))
            Invoke-AbiTool (Join-Path $taskLlvm 'llvm-strip.exe') @('--strip-unneeded',$taskLib)
            $taskNative=[ordered]@{abi=$taskAbiName;library=$taskLib;bytes=(Get-Item -LiteralPath $taskLib).Length;sha256=(Get-FileHash -LiteralPath $taskLib -Algorithm SHA256).Hash.ToLowerInvariant();flags=$taskFlags;compiler=$taskArm.compiler;compilerSha256=$taskArm.compilerSha256;sourceSha256=$taskArm.sourceSha256;probeHeaderSha256=$taskArm.probeHeaderSha256}
            [IO.File]::WriteAllText((Join-Path $taskLibDir 'camera-copy-build.json'),($taskNative|ConvertTo-Json -Depth 8)+[Environment]::NewLine)
        }
        $taskUnaligned=Join-Path $taskAbiStage 'unaligned.apk'
        Invoke-AbiTool (Join-Path $taskTools 'aapt2.exe') @('link','-o',$taskUnaligned,'--manifest',(Join-Path $PSScriptRoot 'AndroidManifest.xml'),'-I',$taskJar,'-A',$taskAssets)
        $taskZip=[IO.Compression.ZipFile]::Open($taskUnaligned,[IO.Compression.ZipArchiveMode]::Update)
        try{
            [IO.Compression.ZipFileExtensions]::CreateEntryFromFile($taskZip,(Join-Path $taskDex 'classes.dex'),'classes.dex',[IO.Compression.CompressionLevel]::Optimal)|Out-Null
            [IO.Compression.ZipFileExtensions]::CreateEntryFromFile($taskZip,(Join-Path $taskLibDir 'liblocaltake_camera_copy.so'),('lib/'+$taskAbiName+'/liblocaltake_camera_copy.so'),[IO.Compression.CompressionLevel]::NoCompression)|Out-Null
        }finally{$taskZip.Dispose()}
        $taskAligned=Join-Path $taskAbiStage 'aligned.apk';$taskApk=Join-Path $taskAbiStage 'abi-control.apk'
        Invoke-AbiTool (Join-Path $taskTools 'zipalign.exe') @('-P','16','-f','4',$taskUnaligned,$taskAligned)
        Invoke-AbiTool (Join-Path $taskTools 'apksigner.bat') @('sign','--ks',$taskKey,'--ks-key-alias','androiddebugkey','--ks-pass','pass:android','--key-pass','pass:android','--out',$taskApk,$taskAligned)
        Invoke-AbiTool (Join-Path $taskTools 'apksigner.bat') @('verify','--verbose',$taskApk)
        Invoke-AbiTool (Join-Path $taskTools 'zipalign.exe') @('-c','-P','16','4',$taskApk)
        $taskResult=[ordered]@{atUtc=[DateTime]::UtcNow.ToString('o');abi=$taskAbiName;apk=$taskApk;sha256=(Get-FileHash -LiteralPath $taskApk -Algorithm SHA256).Hash.ToLowerInvariant();native=$taskNative;signedWithExistingDebugKey=$true;installed=$false;syntheticOnly=$true;rustSourceUsed=$false;permissions=@()}
        [IO.File]::WriteAllText((Join-Path $taskAbiStage 'result.json'),($taskResult|ConvertTo-Json -Depth 9)+[Environment]::NewLine)
        $taskBuilds+=$taskResult
    }
    $taskSummary=[ordered]@{atUtc=[DateTime]::UtcNow.ToString('o');stage=$taskStage;commonClasses=$taskClasses;commonDex=(Join-Path $taskDex 'classes.dex');assets=$taskReference.files;builds=$taskBuilds;onlyCCompilerTargetDiffers=$true}
    [IO.File]::WriteAllText((Join-Path $taskRoot 'work/task155-camera2-abi-builds.json'),($taskSummary|ConvertTo-Json -Depth 12)+[Environment]::NewLine)
    $taskSummary|ConvertTo-Json -Depth 12 -Compress
}finally{[Environment]::SetEnvironmentVariable('PATH',$taskPath,'Process');[Environment]::SetEnvironmentVariable('JAVA_HOME',$taskJavaHome,'Process')}
