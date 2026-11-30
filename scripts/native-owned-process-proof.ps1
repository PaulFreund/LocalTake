param(
    [Parameter(Mandatory = $true)][int]$TaskProcessId,
    [string]$TaskWatchProcessIds = '',
    [string]$TaskExpectedProfilePath = ''
)
$ErrorActionPreference = 'Stop'
if ($TaskProcessId -le 0) { throw 'A positive owned process ID is required' }
$taskAll = @(Get-CimInstance Win32_Process)
$taskRoot = @($taskAll | Where-Object { $_.ProcessId -eq $TaskProcessId }) | Select-Object -First 1
$taskWanted = @{}
$taskWanted[$TaskProcessId] = $true
foreach ($taskNumber in $TaskWatchProcessIds.Split(',', [StringSplitOptions]::RemoveEmptyEntries)) {
    $taskParsed = 0
    if (-not [int]::TryParse($taskNumber, [ref]$taskParsed) -or $taskParsed -le 0) { throw 'Invalid watched process ID' }
    $taskWanted[$taskParsed] = $true
}
$taskDescendants = @{}
if ($null -ne $taskRoot) {
    $taskDescendants[$TaskProcessId] = $taskRoot
    do {
        $taskAdded = $false
        foreach ($taskProcess in $taskAll) {
            if ($taskDescendants.ContainsKey([int]$taskProcess.ParentProcessId) -and -not $taskDescendants.ContainsKey([int]$taskProcess.ProcessId)) {
                # Windows reuses PIDs. An old unrelated process can still name a
                # newly created browser PID as its parent. Require a valid
                # creation-time edge at every generation, not just at the root.
                $taskParent = $taskDescendants[[int]$taskProcess.ParentProcessId]
                if ($null -eq $taskProcess.CreationDate -or $null -eq $taskParent.CreationDate -or
                    $taskProcess.CreationDate.ToUniversalTime() -lt $taskParent.CreationDate.ToUniversalTime()) { continue }
                $taskDescendants[[int]$taskProcess.ProcessId] = $taskProcess
                $taskWanted[[int]$taskProcess.ProcessId] = $true
                $taskAdded = $true
            }
        }
    } while ($taskAdded)
}
function Convert-TaskProcess($TaskProcess) {
    if ($null -eq $TaskProcess) { return $null }
    [ordered]@{
        processId = [int]$TaskProcess.ProcessId
        parentProcessId = [int]$TaskProcess.ParentProcessId
        name = $TaskProcess.Name
        executablePath = $TaskProcess.ExecutablePath
        creationUtc = $TaskProcess.CreationDate.ToUniversalTime().ToString('o')
        expectedProfileArgumentObserved = [bool]($TaskExpectedProfilePath -and $TaskProcess.CommandLine -and $TaskProcess.CommandLine.Contains($TaskExpectedProfilePath, [StringComparison]::OrdinalIgnoreCase))
    }
}
$taskObserved = @($taskAll | Where-Object { $taskWanted.ContainsKey([int]$_.ProcessId) } | ForEach-Object { Convert-TaskProcess $_ })
$taskOut = [ordered]@{
    atUtc = [DateTime]::UtcNow.ToString('o')
    requestedProcessId = $TaskProcessId
    root = Convert-TaskProcess $taskRoot
    observed = $taskObserved
    descendantIds = @($taskDescendants.Keys | Where-Object { $_ -ne $TaskProcessId } | Sort-Object)
    readOnly = $true
    commandLinesNotReturned = $true
}
[Console]::Out.WriteLine(($taskOut | ConvertTo-Json -Depth 6))
