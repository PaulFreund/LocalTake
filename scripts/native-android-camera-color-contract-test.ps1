[CmdletBinding()]
param([string]$Gcc='gcc',[string]$Rustc='rustc')
$ErrorActionPreference='Stop'
$taskRoot=Split-Path -Parent $PSScriptRoot
if([IO.DriveInfo]::new([IO.Path]::GetPathRoot($taskRoot)).AvailableFreeSpace -lt 2GB){throw 'Less than 2 GiB before color kernel contracts'}
$taskStage=Join-Path $taskRoot ('work\android-camera-color-contract-'+[guid]::NewGuid().ToString('N'))
New-Item -ItemType Directory -Path $taskStage | Out-Null
$taskDll=Join-Path $taskStage 'color-contract.dll'
$taskExe=Join-Path $taskStage 'color-contract.exe'
& $Gcc '-std=c11' '-O2' '-shared' '-static-libgcc' '-Wall' '-Wextra' '-Wconversion' '-Werror' (Join-Path $taskRoot 'tests\android-camera-color\ffi.c') '-o' $taskDll
if($LASTEXITCODE -ne 0){throw 'Color C host compile failed'}
& $Rustc '--edition=2024' '--cfg' 'test' '-C' 'opt-level=2' '-C' 'debug-assertions=yes' '-C' 'overflow-checks=yes' (Join-Path $taskRoot 'tests\android-camera-color\contract.rs') '-o' $taskExe
if($LASTEXITCODE -ne 0){throw 'Color Rust reference host compile failed'}
$taskRun=& $taskExe $taskDll
if($LASTEXITCODE -ne 0){throw 'Color kernel contracts failed'}
$taskResult=[ordered]@{atUtc=[DateTime]::UtcNow.ToString('o');directory=$taskStage;checks=($taskRun|ConvertFrom-Json);inputs=@(@('apps/native/android/camera_color.h','apps/native/src/video_source/android_format.rs','tests/android-camera2-source/color_shift.h','tests/android-camera-color/ffi.c','tests/android-camera-color/contract.rs','scripts/native-android-camera-color-contract-test.ps1')|ForEach-Object {[ordered]@{path=$_;sha256=(Get-FileHash -LiteralPath (Join-Path $taskRoot $_) -Algorithm SHA256).Hash.ToLowerInvariant()}})}
[IO.File]::WriteAllText((Join-Path $taskStage 'result.json'),($taskResult|ConvertTo-Json -Depth 6)+[Environment]::NewLine)
$taskResult|ConvertTo-Json -Depth 6 -Compress
