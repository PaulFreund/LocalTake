[CmdletBinding()]
param([Parameter(Mandatory)][string]$OutputDirectory,[string]$SdkRoot=$env:ANDROID_HOME,[switch]$CameraColorProbe,[switch]$DiagnosticX86_64)
$ErrorActionPreference='Stop'
if($DiagnosticX86_64 -and -not $CameraColorProbe){throw 'DiagnosticX86_64 requires the isolated CameraColorProbe.'}
$taskRoot=Split-Path -Parent $PSScriptRoot
if(-not $SdkRoot){$SdkRoot=Join-Path $env:LOCALAPPDATA 'Android\Sdk'}
$taskSdk=(Resolve-Path -LiteralPath $SdkRoot).Path
$taskOutput=(Resolve-Path -LiteralPath $OutputDirectory).Path
$taskWork=(Resolve-Path -LiteralPath (Join-Path $taskRoot 'work')).Path+[IO.Path]::DirectorySeparatorChar
if(-not $taskOutput.StartsWith($taskWork,[StringComparison]::OrdinalIgnoreCase)){throw 'Camera copy output must be an existing own work stage'}
if([IO.DriveInfo]::new([IO.Path]::GetPathRoot($taskOutput)).AvailableFreeSpace -lt 2GB){throw 'Less than 2 GiB free before native camera copy compile'}
$taskTools=Join-Path $taskSdk 'ndk\30.0.16248370\toolchains\llvm\prebuilt\windows-x86_64\bin'
$taskClang=Join-Path $taskTools 'clang.exe'
$taskStrip=Join-Path $taskTools 'llvm-strip.exe'
$taskSource=Join-Path $taskRoot 'apps\native\android\camera_copy.c'
$taskColor=Join-Path $taskRoot 'apps\native\android\camera_color.h'
$taskOrientation=Join-Path $taskRoot 'apps\native\android\camera_orientation.h'
$taskLibrary=Join-Path $taskOutput 'liblocaltake_camera_copy.so'
if(Test-Path -LiteralPath $taskLibrary){throw 'Native camera copy output already exists'}
$taskTarget=if($DiagnosticX86_64){'x86_64-linux-android26'}else{'aarch64-linux-android26'}
$taskAbi=if($DiagnosticX86_64){'x86_64'}else{'arm64-v8a'}
$taskFlags=@(('--target='+$taskTarget),'-std=c11','-O2','-fPIC','-shared','-fvisibility=hidden','-fstack-protector-strong','-D_FORTIFY_SOURCE=2','-Wall','-Wextra','-Wconversion','-Werror','-Wl,-z,max-page-size=16384','-Wl,-z,common-page-size=16384','-Wl,-z,relro','-Wl,-z,now','-Wl,--no-undefined','-Wl,--build-id=sha1','-Wl,-soname,liblocaltake_camera_copy.so')
if($CameraColorProbe){$taskFlags+='-DLOCALTAKE_CAMERA_COLOR_PROBE=1'}
& $taskClang @taskFlags $taskSource '-o' $taskLibrary
if($LASTEXITCODE -ne 0){throw 'Native camera layout copy compile failed'}
& $taskStrip '--strip-unneeded' $taskLibrary
if($LASTEXITCODE -ne 0){throw 'Native camera layout copy strip failed'}
$taskResult=[ordered]@{atUtc=[DateTime]::UtcNow.ToString('o');library=$taskLibrary;bytes=(Get-Item -LiteralPath $taskLibrary).Length;sha256=(Get-FileHash -LiteralPath $taskLibrary -Algorithm SHA256).Hash.ToLowerInvariant();abi=$taskAbi;minimumApi=26;ndk='30.0.16248370';compiler=$taskClang;compilerSha256=(Get-FileHash -LiteralPath $taskClang -Algorithm SHA256).Hash.ToLowerInvariant();flags=$taskFlags;sourceSha256=(Get-FileHash -LiteralPath $taskSource -Algorithm SHA256).Hash.ToLowerInvariant();buildScriptSha256=(Get-FileHash -LiteralPath $PSCommandPath -Algorithm SHA256).Hash.ToLowerInvariant();javaArrayPins=0;retainedPointers=0;diagnosticX86_64=[bool]$DiagnosticX86_64}
$taskResult['colorHeaderSha256']=(Get-FileHash -LiteralPath $taskColor -Algorithm SHA256).Hash.ToLowerInvariant()
$taskResult['orientationHeaderSha256']=(Get-FileHash -LiteralPath $taskOrientation -Algorithm SHA256).Hash.ToLowerInvariant()
$taskResult['cameraColorProbe']=[bool]$CameraColorProbe
if($CameraColorProbe){$taskResult['probeHeaderSha256']=(Get-FileHash -LiteralPath (Join-Path $taskRoot 'tests\android-camera2-source\color_probe.h') -Algorithm SHA256).Hash.ToLowerInvariant()}
if($CameraColorProbe){$taskResult['referenceColorHeaderSha256']=(Get-FileHash -LiteralPath (Join-Path $taskRoot 'tests\android-camera2-source\color_reference.h') -Algorithm SHA256).Hash.ToLowerInvariant()}
if($CameraColorProbe){$taskResult['shiftColorHeaderSha256']=(Get-FileHash -LiteralPath (Join-Path $taskRoot 'tests\android-camera2-source\color_shift.h') -Algorithm SHA256).Hash.ToLowerInvariant()}
[IO.File]::WriteAllText((Join-Path $taskOutput 'camera-copy-build.json'),($taskResult|ConvertTo-Json -Depth 5)+[Environment]::NewLine)
$taskResult|ConvertTo-Json -Depth 5 -Compress
