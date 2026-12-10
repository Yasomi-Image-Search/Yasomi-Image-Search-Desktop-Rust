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
    if ($Mode -eq 'library-smoke') {
        Add-Type -AssemblyName UIAutomationClient
        Add-Type -AssemblyName UIAutomationTypes
        $owned = [System.Windows.Automation.PropertyCondition]::new([System.Windows.Automation.AutomationElement]::ProcessIdProperty, $process.Id)
        $itemType = [System.Windows.Automation.PropertyCondition]::new([System.Windows.Automation.AutomationElement]::ControlTypeProperty, [System.Windows.Automation.ControlType]::MenuItem)
        $named = [System.Windows.Automation.PropertyCondition]::new([System.Windows.Automation.AutomationElement]::NameProperty, 'Open image')
        $condition = [System.Windows.Automation.AndCondition]::new([System.Windows.Automation.AndCondition]::new($owned, $itemType), $named)
        $deadline = [DateTime]::UtcNow.AddSeconds(25)
        $activated = $false
        do {
            $process.Refresh()
            if ($process.HasExited) { throw 'Native library fixture exited before its owned context menu appeared.' }
            $item = [System.Windows.Automation.AutomationElement]::RootElement.FindFirst([System.Windows.Automation.TreeScope]::Descendants, $condition)
            if ($null -ne $item) {
                if ($item.Current.ProcessId -ne $process.Id) { throw 'Context menu belongs to another process.' }
                $pattern = [System.Windows.Automation.InvokePattern]$item.GetCurrentPattern([System.Windows.Automation.InvokePattern]::Pattern)
                $pattern.Invoke()
                $activated = $true
                break
            }
            Start-Sleep -Milliseconds 100
        } while ([DateTime]::UtcNow -lt $deadline)
        if (-not $activated) { throw 'Owned native context-menu Open image action was not found.' }
        Write-Output 'Native Windows context-menu MenuItem InvokePattern passed for the launched process only.'
    }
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
