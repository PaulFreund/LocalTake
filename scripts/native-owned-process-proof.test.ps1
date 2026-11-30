$ErrorActionPreference = 'Stop'
$taskProofPath = Join-Path $PSScriptRoot 'native-owned-process-proof.ps1'
function New-TaskFixtureProcess([int]$TaskId, [int]$TaskParentId, [string]$TaskCreated, [string]$TaskName = 'msedge.exe') {
    [pscustomobject]@{
        ProcessId = $TaskId; ParentProcessId = $TaskParentId; Name = $TaskName
        ExecutablePath = "C:/fixture/$TaskName"; CreationDate = [DateTime]::Parse($TaskCreated).ToUniversalTime()
        CommandLine = '--user-data-dir=C:/fixture/own-profile'
    }
}
# Override only this read-only command for synthetic graph tests. Never stop a
# process; invoke the actual production observation script against each graph.
function Get-CimInstance { param([string]$ClassName); if ($ClassName -ne 'Win32_Process') { throw 'Unexpected class' }; $global:Task155OwnedProcessFixture }
$taskRoot = New-TaskFixtureProcess 100 1 '2026-11-08T12:00:00Z'
$taskChild = New-TaskFixtureProcess 200 100 '2026-11-08T12:00:01Z'
$taskGrandchild = New-TaskFixtureProcess 300 200 '2026-11-08T12:00:02Z'
$taskForeign = New-TaskFixtureProcess 400 200 '2026-11-05T12:00:00Z' 'OneDrive.exe'
$taskCases = @(
    @{ Name = 'current descendants'; Processes = @($taskRoot, $taskChild, $taskGrandchild); Expected = @(200, 300) },
    @{ Name = 'reused parent PID'; Processes = @($taskRoot, $taskChild, $taskForeign); Expected = @(200) },
    @{ Name = 'invalid edge after root'; Processes = @($taskRoot, $taskChild, (New-TaskFixtureProcess 400 200 '2026-11-08T12:00:00Z')); Expected = @(200) },
    @{ Name = 'foreign descendants excluded'; Processes = @($taskRoot, $taskChild, $taskForeign, (New-TaskFixtureProcess 500 400 '2026-11-08T12:00:05Z')); Expected = @(200) },
    @{ Name = 'unordered equal-time valid descendants'; Processes = @((New-TaskFixtureProcess 300 200 '2026-11-08T12:00:01Z'), $taskChild, $taskRoot); Expected = @(200, 300) },
    @{ Name = 'missing birth fails closed'; Processes = @($taskRoot, ([pscustomobject]@{ ProcessId = 200; ParentProcessId = 100; CreationDate = $null })); Expected = @() }
)
$taskResults = foreach ($taskCase in $taskCases) {
    $global:Task155OwnedProcessFixture = $taskCase.Processes
    $taskConsole = [Console]::Out
    $taskCaptured = [IO.StringWriter]::new()
    try {
        [Console]::SetOut($taskCaptured)
        & $taskProofPath -TaskProcessId 100 -TaskExpectedProfilePath 'C:/fixture/own-profile'
    } finally { [Console]::SetOut($taskConsole) }
    $taskObserved = $taskCaptured.ToString() | ConvertFrom-Json
    $taskActual = @($taskObserved.descendantIds | Sort-Object)
    $taskExpected = @($taskCase.Expected | Sort-Object)
    if (($taskActual -join ',') -ne ($taskExpected -join ',')) { throw "Wrong descendants: $($taskCase.Name): $($taskActual -join ',')" }
    if (@($taskObserved.observed | Where-Object { $_.name -eq 'OneDrive.exe' }).Count -ne 0) { throw 'Foreign process admitted' }
    [ordered]@{ name = $taskCase.Name; passed = $true; descendants = $taskActual }
}
Remove-Variable -Name Task155OwnedProcessFixture -Scope Global
[ordered]@{ syntheticOnly = $true; processStops = 0; testsPassed = @($taskResults).Count; cases = @($taskResults) } | ConvertTo-Json -Depth 6
