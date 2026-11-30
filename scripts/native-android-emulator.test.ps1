$ErrorActionPreference = 'Stop'
# Load only the ownership-reader functions; never execute SDK/device actions.
$taskParseErrors = $null
$taskTokens = $null
$taskAst = [Management.Automation.Language.Parser]::ParseFile((Join-Path $PSScriptRoot 'native-android-emulator.ps1'), [ref]$taskTokens, [ref]$taskParseErrors)
if ($taskParseErrors.Count) { throw 'Emulator helper does not parse.' }
foreach ($taskFunctionName in @('Read-TestDeviceName', 'Assert-TestDevice')) {
    $taskFunction = @($taskAst.FindAll({ param($node) $node -is [Management.Automation.Language.FunctionDefinitionAst] -and $node.Name -eq $taskFunctionName }, $true))
    if ($taskFunction.Count -ne 1) { throw "Missing unique function $taskFunctionName" }
    . ([scriptblock]::Create($taskFunction[0].Extent.Text))
}
$taskSerial = 'emulator-5572'
$taskName = 'LocalTakeTask155_0123456789abcdef0123456789abcdef'
$taskAdb = { param([Parameter(ValueFromRemainingArguments)]$Arguments) $global:LASTEXITCODE = $taskMockExit; $taskMockOutput }
$taskCases = @(
    @{ name='offline command'; code=1; output=@(); expected=$null },
    @{ name='successful empty output'; code=0; output=@(); expected=$null },
    @{ name='whitespace output'; code=0; output=@('', '   '); expected=$null },
    @{ name='protocol terminator only'; code=0; output=@('OK'); expected=$null },
    @{ name='exact owned name'; code=0; output=@($taskName, 'OK'); expected=$taskName },
    @{ name='trimmed owned name'; code=0; output=@(('  {0}  ' -f $taskName), '', 'OK'); expected=$taskName },
    @{ name='different device'; code=0; output=@('ForeignDevice', 'OK'); expected='ForeignDevice' }
)
$taskOriginalExitCode = $global:LASTEXITCODE
try {
    foreach ($taskCase in $taskCases) {
        $taskMockExit = $taskCase.code
        $taskMockOutput = $taskCase.output
        $taskObserved = Read-TestDeviceName
        if ($taskObserved -cne $taskCase.expected) { throw "Unexpected name for $($taskCase.name)" }
        $taskFailure = $null
        try { Assert-TestDevice } catch { $taskFailure = $_.Exception.Message }
        if ($taskCase.expected -ceq $taskName) {
            if ($taskFailure) { throw "Owned device refused: $taskFailure" }
        } elseif ($taskFailure -ne "Refusing to operate on an unverified device at $taskSerial.") {
            throw "Ownership refusal missing for $($taskCase.name)"
        }
    }
} finally { $global:LASTEXITCODE = $taskOriginalExitCode }
Write-Output 'PASS: 7 emulator identity cases; offline/empty/different devices remain refused; no SDK or device invoked.'
