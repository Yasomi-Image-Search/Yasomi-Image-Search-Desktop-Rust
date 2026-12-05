param([string]$Executable = 'target/debug/yasomi-desktop.exe')
$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName UIAutomationClient
Add-Type -AssemblyName UIAutomationTypes
$env:SLINT_BACKEND = 'winit-software'
$binary = (Resolve-Path -LiteralPath $Executable).Path
$process = Start-Process -FilePath $binary -ArgumentList '--ui-automation-smoke','--no-system-fonts','--snapshot','docs/screenshots/accessibility-settings.png' -PassThru -WindowStyle Hidden
function Find-OwnedControl([string]$property, [string]$value) {
    $deadline = [DateTime]::UtcNow.AddSeconds(10)
    do {
        $process.Refresh()
        if ($process.HasExited) { throw 'Native accessibility window exited before the expected control.' }
        $root = if ($process.MainWindowHandle -ne 0) { [System.Windows.Automation.AutomationElement]::FromHandle($process.MainWindowHandle) } else { $null }
        if ($null -ne $root) {
            if ($root.Current.ProcessId -ne $process.Id) { throw 'Accessibility root belongs to another process.' }
            $identifier = if ($property -eq 'id') { [System.Windows.Automation.AutomationElement]::AutomationIdProperty } else { [System.Windows.Automation.AutomationElement]::NameProperty }
            $match = [System.Windows.Automation.PropertyCondition]::new($identifier, $value)
            $button = [System.Windows.Automation.PropertyCondition]::new([System.Windows.Automation.AutomationElement]::ControlTypeProperty, [System.Windows.Automation.ControlType]::Button)
            $condition = [System.Windows.Automation.AndCondition]::new($match, $button)
            $control = $root.FindFirst([System.Windows.Automation.TreeScope]::Descendants, $condition)
            if ($null -ne $control -and $control.Current.IsEnabled) { return $control }
        }
        Start-Sleep -Milliseconds 100
    } while ([DateTime]::UtcNow -lt $deadline)
    throw "Owned native accessibility control was not found: $property=$value"
}
function Invoke-OwnedControl([string]$property, [string]$value) {
    $control = Find-OwnedControl $property $value
    if (-not $control.Current.IsEnabled) { throw "Expected enabled control: $value" }
    $pattern = [System.Windows.Automation.InvokePattern]$control.GetCurrentPattern([System.Windows.Automation.InvokePattern]::Pattern)
    $pattern.Invoke()
    Start-Sleep -Milliseconds 400
}
try {
    Invoke-OwnedControl 'name' 'Hybrid Search'
    $favorite = Find-OwnedControl 'name' 'Add favorite: Accessibility fixture'
    if (-not $favorite.Current.IsEnabled) { throw 'Synthetic media favorite needs a meaningful accessible button label.' }
    Invoke-OwnedControl 'id' 'media-0'
    Invoke-OwnedControl 'id' 'viewer-close'
    Invoke-OwnedControl 'name' 'Discover'
    Invoke-OwnedControl 'id' 'provider-pinterest'
    Invoke-OwnedControl 'name' 'Settings'
    if (-not $process.WaitForExit(10000)) { throw 'Native accessibility workflow did not exit.' }
    $process.WaitForExit()
    if ($process.ExitCode -ne 0) { throw "Native accessibility workflow failed with $($process.ExitCode)." }
    Write-Output 'Native Windows UI Automation InvokePattern passed (Actions, provider card and synthetic media card/viewer; no live provider call).'
} finally {
    $process.Refresh()
    if (-not $process.HasExited) { $process.Kill(); $process.WaitForExit() }
    $process.Dispose()
}
