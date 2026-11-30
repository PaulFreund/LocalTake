[CmdletBinding()]
param(
    [Parameter(Mandatory)][ValidateSet('Start', 'Status', 'Stop')][string]$Action,
    [Parameter(Mandatory)][string]$DeviceFile,
    [ValidateRange(15, 600)][int]$TimeoutSeconds = 180,
    [switch]$SyntheticCameras,
    [switch]$BootDiagnostics,
    [ValidateRange(2048, 4096)][int]$MemoryMiB = 2048,
    [ValidateRange(2, 4)][int]$Cores = 2
)
$ErrorActionPreference = 'Stop'
if ($SyntheticCameras -and $Action -ne 'Start') { throw 'SyntheticCameras is a Start-only software camera override.' }
if ($BootDiagnostics -and $Action -ne 'Start') { throw 'BootDiagnostics is a Start-only logging option.' }
if ($Action -ne 'Start' -and ($PSBoundParameters.ContainsKey('MemoryMiB') -or $PSBoundParameters.ContainsKey('Cores'))) { throw 'MemoryMiB and Cores are Start-only resource overrides.' }
$taskRoot = Split-Path -Parent $PSScriptRoot
$taskWork = [IO.Path]::GetFullPath((Join-Path $taskRoot 'work')) + [IO.Path]::DirectorySeparatorChar
$taskDescriptor = Get-Content -LiteralPath $DeviceFile -Raw | ConvertFrom-Json
function Assert-TestPath([string]$Value) {
    $taskResolved = (Resolve-Path -LiteralPath $Value).Path
    if (-not $taskResolved.StartsWith($taskWork, [StringComparison]::OrdinalIgnoreCase)) {
        throw "Test device path must be inside the project's work directory: $taskResolved"
    }
    return $taskResolved
}
$taskDirectory = Assert-TestPath $taskDescriptor.directory
$taskAvdHome = Assert-TestPath $taskDescriptor.avdHome
$taskAvdPath = Assert-TestPath $taskDescriptor.avdPath
$taskName = [string]$taskDescriptor.avdName
if ($taskName -notmatch '^LocalTake(?:Task155|Test)_[a-f0-9]{32}$') { throw 'Not an explicitly isolated LocalTake test AVD.' }
$taskSerial = [string]$taskDescriptor.serial
if ($taskSerial -notmatch '^emulator-(\d+)$') { throw 'Only an emulator serial is accepted.' }
$taskPort = [int]$Matches[1]
if ($taskPort -lt 5554 -or $taskPort -gt 5682 -or $taskPort % 2) { throw 'Invalid emulator console port.' }
$taskRegistry = Get-Content -LiteralPath (Join-Path $taskAvdHome ($taskName + '.ini'))
if ($taskRegistry -notcontains ('path=' + $taskAvdPath)) { throw 'AVD registry path differs from the descriptor.' }
$taskConfig = Get-Content -LiteralPath (Join-Path $taskAvdPath 'config.ini') | ForEach-Object { $_ -replace '\s*=\s*', '=' }
foreach ($taskSetting in @('hw.camera.back=none', 'hw.camera.front=none', 'hw.audioInput=no', 'hw.audioOutput=no')) {
    if ($taskConfig -notcontains $taskSetting) { throw "Isolated device prerequisite missing: $taskSetting" }
}
$taskSdk = (Resolve-Path -LiteralPath $taskDescriptor.sdk).Path
$taskAdb = Join-Path $taskSdk 'platform-tools\adb.exe'
function Read-TestDeviceName {
    $taskAnswer = & $taskAdb -s $taskSerial emu avd name 2>$null
    if ($LASTEXITCODE -ne 0) { return $null }
    $taskNameLine = $taskAnswer | Where-Object { $_ -is [string] -and $_.Trim() -and $_.Trim() -ne 'OK' } | Select-Object -First 1
    if ($null -eq $taskNameLine) { return $null }
    return $taskNameLine.Trim()
}
function Assert-TestDevice {
    if ((Read-TestDeviceName) -ne $taskName) { throw "Refusing to operate on an unverified device at $taskSerial." }
}
# Start discovery itself can launch the ADB daemon. Reject an already full
# workspace before that first side effect; Status/Stop remain available.
if ($Action -eq 'Start' -and [IO.DriveInfo]::new([IO.Path]::GetPathRoot($taskAvdPath)).AvailableFreeSpace -lt 2GB) { throw 'Less than 2 GiB free before SDK discovery.' }
$taskConnected = @(& $taskAdb devices) -match ('^' + [regex]::Escape($taskSerial) + '\s')
if ($LASTEXITCODE -ne 0) { throw 'ADB device discovery failed.' }
if ($Action -eq 'Status') {
    if (-not $taskConnected) { @{ serial=$taskSerial; running=$false } | ConvertTo-Json -Compress; return }
    Assert-TestDevice
    $taskBooted = (& $taskAdb -s $taskSerial shell getprop sys.boot_completed).Trim() -eq '1'
    @{ serial=$taskSerial; avdName=$taskName; running=$true; booted=$taskBooted } | ConvertTo-Json -Compress
    return
}
if ($Action -eq 'Stop') {
    if ($taskConnected) {
        Assert-TestDevice
        & $taskAdb -s $taskSerial emu kill
        if ($LASTEXITCODE -ne 0) { throw 'Verified emulator shutdown failed.' }
        $taskDeadline = [DateTime]::UtcNow.AddSeconds($TimeoutSeconds)
        do {
            $taskConnected = @(& $taskAdb devices) -match ('^' + [regex]::Escape($taskSerial) + '\s')
            if (-not $taskConnected) { break }
            Start-Sleep -Seconds 1
        } while ([DateTime]::UtcNow -lt $taskDeadline)
        if ($taskConnected) { throw 'Verified emulator remains connected after shutdown.' }
    }
    @{ serial=$taskSerial; stopped=$true } | ConvertTo-Json -Compress
    return
}
if ($taskConnected) { Assert-TestDevice; throw 'The test emulator is already running. Use Status or Stop explicitly.' }
if ([Net.NetworkInformation.IPGlobalProperties]::GetIPGlobalProperties().GetActiveTcpListeners() | Where-Object { $_.Port -in @($taskPort, ($taskPort + 1)) }) { throw 'The selected emulator ports are occupied.' }
if ([IO.DriveInfo]::new([IO.Path]::GetPathRoot($taskAvdPath)).AvailableFreeSpace -lt 2GB) { throw 'Less than 2 GiB free for this existing test device.' }
$taskRun = Join-Path $taskDirectory ('start-' + [guid]::NewGuid().ToString('N'))
New-Item -ItemType Directory -Path $taskRun | Out-Null
$taskPreviousAvdHome = [Environment]::GetEnvironmentVariable('ANDROID_AVD_HOME', 'Process')
# Only software emulation or disabled cameras; no host webcam/scene/file modes.
# CLI overrides leave the checked, camera-disabled AVD configuration unchanged.
$taskCameraMode = if ($SyntheticCameras) { 'emulated' } else { 'none' }
$taskArguments = @('-avd', $taskName, '-no-window', '-no-audio', '-no-snapshot', '-no-boot-anim', '-no-metrics', '-camera-back', $taskCameraMode, '-camera-front', $taskCameraMode, '-gpu', 'swiftshader', '-cores', [string]$Cores, '-memory', [string]$MemoryMiB, '-port', [string]$taskPort)
if ($BootDiagnostics) { $taskArguments += @('-show-kernel', '-logcat', '*:w', '-debug', 'time') }
$taskReady = $false
try {
    [Environment]::SetEnvironmentVariable('ANDROID_AVD_HOME', $taskAvdHome, 'Process')
    $taskProcess = Start-Process -FilePath (Join-Path $taskSdk 'emulator\emulator.exe') -ArgumentList $taskArguments -WindowStyle Hidden -PassThru -RedirectStandardOutput (Join-Path $taskRun 'stdout.log') -RedirectStandardError (Join-Path $taskRun 'stderr.log')
    $taskDeadline = [DateTime]::UtcNow.AddSeconds($TimeoutSeconds)
    do {
        if ($taskProcess.HasExited) { throw "Emulator exited before boot; see $taskRun" }
        $taskConnected = @(& $taskAdb devices) -match ('^' + [regex]::Escape($taskSerial) + '\s+device$')
        if ($taskConnected) {
            Assert-TestDevice
            $taskBooted = (& $taskAdb -s $taskSerial shell getprop sys.boot_completed).Trim() -eq '1'
            $taskPackage = & $taskAdb -s $taskSerial shell cmd package path android 2>$null
            if ($taskBooted -and $LASTEXITCODE -eq 0 -and $taskPackage -match '^package:') { $taskReady=$true; break }
        }
        Start-Sleep -Seconds 2
    } while ([DateTime]::UtcNow -lt $taskDeadline)
    if (-not $taskReady) { throw "Android did not become ready; see $taskRun" }
    $taskResult = [ordered]@{ serial=$taskSerial; avdName=$taskName; booted=$true; processId=$taskProcess.Id; runDirectory=$taskRun; readyAtUtc=[DateTime]::UtcNow.ToString('o'); args=$taskArguments; syntheticCameras=[bool]$SyntheticCameras }
    $taskResult | ConvertTo-Json -Depth 5 | Set-Content -LiteralPath (Join-Path $taskRun 'result.json') -Encoding utf8NoBOM
    $taskResult | ConvertTo-Json -Compress -Depth 5
} finally {
    $taskOldValue = if ($null -eq $taskPreviousAvdHome) { [NullString]::Value } else { $taskPreviousAvdHome }
    [Environment]::SetEnvironmentVariable('ANDROID_AVD_HOME', $taskOldValue, 'Process')
    if (-not $taskReady -and $taskProcess) {
        # Never adopt or kill a different device, including one that took this port.
        if ((Read-TestDeviceName) -eq $taskName) { & $taskAdb -s $taskSerial emu kill | Out-Null }
    }
}
