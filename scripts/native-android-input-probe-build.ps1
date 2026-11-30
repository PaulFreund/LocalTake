[CmdletBinding()]
param([string]$SdkRoot = $env:ANDROID_HOME)
$ErrorActionPreference = 'Stop'
$taskRoot = Split-Path -Parent $PSScriptRoot
if (-not $SdkRoot) { $SdkRoot = Join-Path $env:LOCALAPPDATA 'Android\Sdk' }
$taskSdk = (Resolve-Path -LiteralPath $SdkRoot).Path
$taskTools = Join-Path $taskSdk 'build-tools\36.0.0'
$taskJar = Join-Path $taskSdk 'platforms\android-36\android.jar'
$taskKey = Join-Path $env:USERPROFILE '.android\debug.keystore'
if (-not (Test-Path -LiteralPath $taskKey -PathType Leaf)) { throw 'The existing debug key is required; no key is created.' }
$taskSource = Join-Path $taskRoot 'tests\android-input'
$taskStage = Join-Path $taskRoot ('work\android-input-probe-' + [guid]::NewGuid().ToString('N'))
New-Item -ItemType Directory -Path $taskStage | Out-Null
$taskClasses = Join-Path $taskStage 'classes'
$taskDex = Join-Path $taskStage 'dex'
New-Item -ItemType Directory -Path $taskClasses, $taskDex | Out-Null
function Invoke-ProbeTool([string]$Tool, [string[]]$ToolArgs) {
    & $Tool @ToolArgs
    if ($LASTEXITCODE -ne 0) { throw "Input probe build failed: $Tool (exit $LASTEXITCODE)" }
}
$taskSources = @(Get-ChildItem -LiteralPath (Join-Path $taskSource 'src\org\localtake\inputprobe') -Filter '*.java' | ForEach-Object FullName)
Invoke-ProbeTool 'javac' (@('--release', '8', '-classpath', $taskJar, '-d', $taskClasses) + $taskSources)
$taskClassFiles = @(Get-ChildItem -LiteralPath $taskClasses -Filter '*.class' -Recurse | ForEach-Object FullName)
Invoke-ProbeTool (Join-Path $taskTools 'd8.bat') (@('--debug', '--min-api', '26', '--lib', $taskJar, '--output', $taskDex) + $taskClassFiles)
$taskResources = Join-Path $taskStage 'resources.zip'
Invoke-ProbeTool (Join-Path $taskTools 'aapt2.exe') @('compile', '--dir', (Join-Path $taskSource 'res'), '-o', $taskResources)
$taskUnsigned = Join-Path $taskStage 'unaligned.apk'
Invoke-ProbeTool (Join-Path $taskTools 'aapt2.exe') @('link', '-o', $taskUnsigned, '--manifest', (Join-Path $taskSource 'AndroidManifest.xml'), '-I', $taskJar, $taskResources)
$taskZip = [IO.Compression.ZipFile]::Open($taskUnsigned, [IO.Compression.ZipArchiveMode]::Update)
try { [IO.Compression.ZipFileExtensions]::CreateEntryFromFile($taskZip, (Join-Path $taskDex 'classes.dex'), 'classes.dex', [IO.Compression.CompressionLevel]::Optimal) | Out-Null }
finally { $taskZip.Dispose() }
$taskAligned = Join-Path $taskStage 'aligned.apk'
$taskApk = Join-Path $taskStage 'localtake-input-probe.apk'
Invoke-ProbeTool (Join-Path $taskTools 'zipalign.exe') @('-f', '4', $taskUnsigned, $taskAligned)
Invoke-ProbeTool (Join-Path $taskTools 'apksigner.bat') @('sign', '--ks', $taskKey, '--ks-key-alias', 'androiddebugkey', '--ks-pass', 'pass:android', '--key-pass', 'pass:android', '--out', $taskApk, $taskAligned)
Invoke-ProbeTool (Join-Path $taskTools 'apksigner.bat') @('verify', '--verbose', $taskApk)
$taskResult = [ordered]@{ apk=$taskApk; sha256=(Get-FileHash -LiteralPath $taskApk -Algorithm SHA256).Hash.ToLowerInvariant(); bytes=(Get-Item -LiteralPath $taskApk).Length; installed=$false; testOnly=$true }
$taskResult | ConvertTo-Json | Set-Content -LiteralPath (Join-Path $taskStage 'result.json') -Encoding utf8NoBOM
$taskResult | ConvertTo-Json -Compress
