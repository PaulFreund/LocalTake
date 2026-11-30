[CmdletBinding()]
param([string]$SdkRoot=$env:ANDROID_HOME)
$ErrorActionPreference='Stop'
$taskRoot=Split-Path -Parent $PSScriptRoot
if(-not $SdkRoot){$SdkRoot=Join-Path $env:LOCALAPPDATA 'Android\Sdk'}
$taskJar=Join-Path (Resolve-Path -LiteralPath $SdkRoot).Path 'platforms\android-36\android.jar'
if(-not (Test-Path -LiteralPath $taskJar -PathType Leaf)){throw 'Existing API36 Android jar required'}
if([IO.DriveInfo]::new([IO.Path]::GetPathRoot($taskRoot)).AvailableFreeSpace -lt 2GB){throw 'Less than 2 GiB free before contract compile'}
$taskStage=Join-Path $taskRoot ('work\android-camera-source-contract-'+[guid]::NewGuid().ToString('N'))
New-Item -ItemType Directory -Path $taskStage|Out-Null
$taskProduction=@(Get-ChildItem -LiteralPath (Join-Path $taskRoot 'apps\native\android\src\org\localtake\studio') -File -Filter '*.java'|Sort-Object Name|ForEach-Object FullName)
$taskClasses=@('CameraStateTest','CameraOwnershipTest','CameraMailboxTest','CameraFrameTest','CameraPermissionTest','CameraInventoryTest','AudioInventoryTest')
$taskTests=$taskClasses|ForEach-Object {Join-Path $taskRoot ('tests\android-devices-contract\'+$_+'.java')}
& javac --release 8 -classpath $taskJar -d $taskStage @taskProduction @taskTests
if($LASTEXITCODE -ne 0){throw 'Java contract compile failed'}
foreach($taskClass in $taskClasses){
    & java '-Xmx128m' '-XX:MaxDirectMemorySize=64m' -classpath ($taskStage+';'+$taskJar) ('org.localtake.studio.'+$taskClass)
    if($LASTEXITCODE -ne 0){throw 'Java contract failed'}
}
$taskResult=[ordered]@{atUtc=[DateTime]::UtcNow.ToString('o');directory=$taskStage;stateGroups=4;ownershipGroups=5;mailboxGroups=10;frameGroups=5;permissionGroups=3;cameraGroups=3;audioGroups=3;passed=$true;androidServiceCalls=0;inputs=@($taskProduction+$taskTests|ForEach-Object {[ordered]@{path=[IO.Path]::GetRelativePath($taskRoot,$_).Replace('\','/');sha256=(Get-FileHash -LiteralPath $_ -Algorithm SHA256).Hash.ToLowerInvariant()}})}
[IO.File]::WriteAllText((Join-Path $taskStage 'result.json'),($taskResult|ConvertTo-Json -Depth 5)+[Environment]::NewLine)
$taskResult|ConvertTo-Json -Depth 5 -Compress
