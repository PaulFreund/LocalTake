[CmdletBinding()]
param(
    [ValidateSet('Build', 'Test', 'Release')][string]$Action = 'Build',
    [string]$SigningThumbprint,
    [string]$TimestampUrl
)

$ErrorActionPreference = 'Stop'
if (-not $IsWindows) { throw 'Use Cargo and the platform CMake/C toolchain directly on this platform.' }
$taskRoot = Split-Path -Parent $PSScriptRoot
$taskOldEnvironment = @{}
foreach ($name in @('PATH', 'CMAKE_GENERATOR', 'CMAKE_BUILD_PARALLEL_LEVEL', 'CARGO_BUILD_JOBS', 'RUSTFLAGS')) {
    $taskOldEnvironment[$name] = [Environment]::GetEnvironmentVariable($name, 'Process')
}
$taskResult = 1
Push-Location -LiteralPath $taskRoot
try {
    $taskVsWhere = Join-Path ${env:ProgramFiles(x86)} 'Microsoft Visual Studio\Installer\vswhere.exe'
    if (Test-Path -LiteralPath $taskVsWhere) {
        $taskVsRoot = & $taskVsWhere -latest -products '*' -requires Microsoft.VisualStudio.Component.VC.Tools.x86.x64 -property installationPath
        if ($taskVsRoot) {
            $taskCmakeRoot = Join-Path $taskVsRoot 'Common7\IDE\CommonExtensions\Microsoft\CMake'
            $env:PATH = (Join-Path $taskCmakeRoot 'Ninja') + ';' + (Join-Path $taskCmakeRoot 'CMake\bin') + ';' + $env:PATH
        }
    }
    foreach ($name in @('cargo', 'cmake', 'ninja')) {
        if (-not (Get-Command $name -CommandType Application -ErrorAction SilentlyContinue)) {
            throw "Native Windows build requires $name in PATH or the Visual Studio CMake tools."
        }
    }
    # The bundled codec uses CMake. Ninja drives MSVC directly, including in
    # environments where MSBuild FileTracker rejects an inherited path.
    $env:CMAKE_GENERATOR = 'Ninja'
    $env:CMAKE_BUILD_PARALLEL_LEVEL = '2'
    $env:CARGO_BUILD_JOBS = '2'
    $taskCargoArgs = if ($Action -eq 'Test') {
        @('test', '--workspace', '--all-features', '--offline', '--locked', '--lib', '--bins', '--test', '*')
    } elseif ($Action -eq 'Release') {
        # Standalone Windows release (Paul, 25.11.): one exe, no console, no
        # Visual C++ runtime to install. The C runtime is linked statically,
        # the release profile removes debug assertions (GUI subsystem, see
        # main.rs) and strips symbols. Unlike the workspace default it keeps
        # unwinding: worker guards retire live/original state on a panic
        # instead of aborting a recording. opt-level 3 keeps preview and
        # screen conversion as fast as the tested candidates. Own target dir,
        # so the static runtime never mixes with ordinary build caches.
        $env:RUSTFLAGS = '-C target-feature=+crt-static'
        @('build', '-p', 'localtake-native', '--bin', 'localtake-native', '--release',
          '--offline', '--locked', '--target-dir', 'target/windows-release',
          '--config', 'profile.release.opt-level=3',
          '--config', 'profile.release.panic="unwind"')
    } else {
        # Screen conversion runs in this package and must keep up with the
        # compositor's time boundary. Optimize the application without changing
        # dependency profiles, debug assertions, overflow checks or test builds.
        # A product build uses default features; optional probe examples are
        # selected explicitly by their own checks, not shipped by this action.
        @('build', '--workspace', '--offline', '--locked', '--bins',
          '--config', 'profile.dev.package.localtake-native.opt-level=3')
    }
    & cargo @taskCargoArgs
    $taskResult = $LASTEXITCODE
    if ($taskResult -eq 0 -and $Action -eq 'Release' -and $SigningThumbprint) {
        if ($SigningThumbprint -notmatch '^[a-fA-F0-9]{40}$' -or $TimestampUrl -notmatch '^https://[^\s]+$') {
            throw 'Set the signature certificate thumbprint and an HTTPS timestamp service.'
        }
        $taskSignTool = (Get-Command signtool.exe -CommandType Application -ErrorAction Stop).Source
        $taskExe = Join-Path $taskRoot 'target\windows-release\release\localtake-native.exe'
        & $taskSignTool sign /sha1 $SigningThumbprint /fd SHA256 /tr $TimestampUrl /td SHA256 $taskExe
        if ($LASTEXITCODE -ne 0) { throw 'Windows signing failed.' }
        & $taskSignTool verify /pa /tw $taskExe
        if ($LASTEXITCODE -ne 0) { throw 'Windows signature or timestamp verification failed.' }
        $taskSignature = Get-AuthenticodeSignature -LiteralPath $taskExe
        if ($taskSignature.Status -ne 'Valid' -or $taskSignature.SignerCertificate.Thumbprint -ne $SigningThumbprint) {
            throw 'Windows signer does not match the selected release certificate.'
        }
    }
} finally {
    foreach ($name in $taskOldEnvironment.Keys) {
        $taskPrevious = if ($null -eq $taskOldEnvironment[$name]) { [NullString]::Value } else { $taskOldEnvironment[$name] }
        [Environment]::SetEnvironmentVariable($name, $taskPrevious, 'Process')
    }
    Pop-Location
}
exit $taskResult
