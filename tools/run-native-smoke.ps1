param(
    [string]$Executable = 'target/release/yasomi-desktop.exe',
    [ValidateSet('smoke-test','presentation-smoke','live-smoke','startup-smoke','browsing-smoke','library-smoke','settings-smoke','keyboard-smoke','shutdown-smoke')][string]$Mode = 'smoke-test',
    [ValidateSet('winit-software','winit-femtovg','platform-default')][string]$Renderer = 'winit-software',
    [string]$Snapshot,
    [string]$Metrics,
    [switch]$NoSystemFonts,
    [switch]$Light
)
$ErrorActionPreference = 'Stop'
if ($Renderer -eq 'platform-default') { Remove-Item Env:SLINT_BACKEND -ErrorAction SilentlyContinue } else { $env:SLINT_BACKEND = $Renderer }
$nativeArguments = @("--$Mode")
if ($Snapshot) { $nativeArguments += @('--snapshot', ('"{0}"' -f $Snapshot)) }
if ($Metrics) { $nativeArguments += @('--metrics', ('"{0}"' -f $Metrics)) }
if ($NoSystemFonts) { $nativeArguments += '--no-system-fonts' }
if ($Light) { $nativeArguments += '--light-smoke' }
$errorLog = Join-Path (Get-Location) "target/native-$Mode-$Renderer.stderr.log"
$env:RUST_BACKTRACE = '1'
$process = Start-Process -FilePath (Resolve-Path -LiteralPath $Executable).Path -ArgumentList $nativeArguments -RedirectStandardError $errorLog -PassThru -WindowStyle Hidden
try {
    $limit = if ($Mode -eq 'shutdown-smoke') { 12000 } else { 60000 }
    if (-not $process.WaitForExit($limit)) { throw "Native $Mode exceeded $($limit / 1000) seconds." }
    $process.WaitForExit()
    if ($process.ExitCode -ne 0) { throw "Native $Mode failed with exit $($process.ExitCode)." }
    Write-Output "Native $Mode passed with $Renderer."
} finally {
    $process.Refresh()
    if (-not $process.HasExited) { $process.Kill(); $process.WaitForExit() }
    if (Test-Path -LiteralPath $errorLog) { Get-Content -LiteralPath $errorLog }
    $process.Dispose()
}
