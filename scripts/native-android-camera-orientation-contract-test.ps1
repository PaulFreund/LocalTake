[CmdletBinding()]
param([string]$SdkRoot=$env:ANDROID_HOME)
$ErrorActionPreference='Stop'
$taskRoot=Split-Path -Parent $PSScriptRoot
if([IO.DriveInfo]::new([IO.Path]::GetPathRoot($taskRoot)).AvailableFreeSpace -lt 2GB){throw 'Less than 2 GiB before JNI host compile'}
if(-not $SdkRoot){$SdkRoot=Join-Path $env:LOCALAPPDATA 'Android\Sdk'}
$taskJar=Join-Path $SdkRoot 'platforms\android-36\android.jar'
$taskJdk=Split-Path -Parent (Split-Path -Parent (Get-Command javac).Source)
$taskGcc='C:\DevApps\build-support\mingw-x86-64-posix-seh-ucrt-rt-v11-rev1\bin\gcc.exe'
$taskStage=Join-Path $taskRoot ('work\android-camera-orientation-contract-'+[guid]::NewGuid().ToString('N'))
New-Item -ItemType Directory -Path $taskStage|Out-Null
$taskSource=Join-Path $taskRoot 'apps\native\android\camera_copy.c'
$taskLibrary=Join-Path $taskStage 'localtake_camera_copy.dll'
& $taskGcc '-std=c11' '-O2' '-shared' '-Wall' '-Wextra' '-Wconversion' '-Werror' ('-I'+(Join-Path $taskJdk 'include')) ('-I'+(Join-Path $taskJdk 'include\win32')) $taskSource '-o' $taskLibrary
if($LASTEXITCODE -ne 0){throw 'Host JNI C compile failed'}
$taskInputs=@('apps/native/android/src/org/localtake/studio/CameraFrame.java','apps/native/android/src/org/localtake/studio/CameraCoordinates.java','apps/native/android/src/org/localtake/studio/NativeCameraCopy.java','tests/android-devices-contract/CameraFrameTest.java','tests/android-devices-contract/CameraOrientationTest.java','apps/native/android/camera_copy.c','apps/native/android/camera_color.h','apps/native/android/camera_orientation.h','scripts/native-android-camera-orientation-contract-test.ps1')
$taskJava=@($taskInputs|Where-Object {$_ -like '*.java'}|ForEach-Object {Join-Path $taskRoot $_})
& javac --release 8 -classpath $taskJar -d $taskStage @taskJava
if($LASTEXITCODE -ne 0){throw 'Host JNI Java compile failed'}
$taskText=& java '-Xmx192m' '-XX:MaxDirectMemorySize=160m' '--enable-native-access=ALL-UNNAMED' ('-Djava.library.path='+$taskStage) '-classpath' ($taskStage+';'+$taskJar) 'org.localtake.studio.CameraOrientationTest'
if($LASTEXITCODE -ne 0){throw 'Host JNI contracts failed'}
$taskText|ForEach-Object {Write-Output $_}
$taskChecks=$taskText|Where-Object {$_ -like '{*'}|Select-Object -Last 1|ConvertFrom-Json
$taskResult=[ordered]@{atUtc=[DateTime]::UtcNow.ToString('o');directory=$taskStage;host='Windows x64 JDK, not Android runtime';compiler=$taskGcc;compilerSha256=(Get-FileHash -LiteralPath $taskGcc -Algorithm SHA256).Hash.ToLowerInvariant();librarySha256=(Get-FileHash -LiteralPath $taskLibrary -Algorithm SHA256).Hash.ToLowerInvariant();checks=$taskChecks;inputs=@($taskInputs|ForEach-Object {[ordered]@{path=$_;sha256=(Get-FileHash -LiteralPath (Join-Path $taskRoot $_) -Algorithm SHA256).Hash.ToLowerInvariant()}})}
[IO.File]::WriteAllText((Join-Path $taskStage 'result.json'),($taskResult|ConvertTo-Json -Depth 7)+[Environment]::NewLine)
$taskResult|ConvertTo-Json -Depth 7 -Compress
