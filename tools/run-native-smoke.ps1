param(
    [string]$Executable = 'target/release/yasomi-desktop.exe',
    [ValidateSet('smoke-test','presentation-smoke','live-smoke','startup-smoke')][string]$Mode = 'smoke-test',
    [ValidateSet('winit-software','winit-femtovg')][string]$Renderer = 'winit-software',
    [string]$Snapshot,
    [string]$Metrics,
    [switch]$NoSystemFonts,
    [switch]$Light
)
$ErrorActionPreference = 'Stop'
$env:SLINT_BACKEND = $Renderer
$nativeArguments = @("--$Mode")
if ($Snapshot) { $nativeArguments += @('--snapshot', ('"{0}"' -f $Snapshot)) }
if ($Metrics) { $nativeArguments += @('--metrics', ('"{0}"' -f $Metrics)) }
if ($NoSystemFonts) { $nativeArguments += '--no-system-fonts' }
if ($Light) { $nativeArguments += '--light-smoke' }
$process = Start-Process -FilePath (Resolve-Path -LiteralPath $Executable).Path -ArgumentList $nativeArguments -PassThru -WindowStyle Hidden
try {
    if (-not $process.WaitForExit(60000)) { throw "Native $Mode exceeded 60 seconds." }
    $process.WaitForExit()
    if ($process.ExitCode -ne 0) { throw "Native $Mode failed with exit $($process.ExitCode)." }
    Write-Output "Native $Mode passed with $Renderer."
} finally {
    $process.Refresh()
    if (-not $process.HasExited) { $process.Kill(); $process.WaitForExit() }
    $process.Dispose()
}
