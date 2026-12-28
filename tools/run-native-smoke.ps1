param(
    [string]$Executable = 'target/release/yasomi-desktop.exe',
    [ValidateSet('smoke-test','presentation-smoke','live-smoke','startup-smoke','browsing-smoke','library-smoke','settings-smoke','keyboard-smoke','shutdown-smoke','offline-smoke','corrupt-store-smoke','future-store-smoke','ux-smoke','account-error-smoke','resume-provider-smoke','web-smoke')][string]$Mode = 'smoke-test',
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
$process = $null
$launchNative = { Start-Process -FilePath (Resolve-Path -LiteralPath $Executable).Path -ArgumentList $nativeArguments -RedirectStandardError $errorLog -PassThru -WindowStyle Hidden }
try {
    if ($Mode -eq 'library-smoke') {
        Add-Type -AssemblyName UIAutomationClient
        Add-Type -AssemblyName UIAutomationTypes
        Add-Type -TypeDefinition @'
using System;
using System.Runtime.InteropServices;
using System.Text;
public static class NativeMenuProbe {
    private delegate bool EnumProc(IntPtr window, IntPtr parameter);
    [DllImport("user32.dll")] private static extern bool EnumWindows(EnumProc callback, IntPtr parameter);
    [DllImport("user32.dll")] private static extern uint GetWindowThreadProcessId(IntPtr window, out uint pid);
    [DllImport("user32.dll", CharSet=CharSet.Unicode)] private static extern int GetClassName(IntPtr window, StringBuilder text, int length);
    [DllImport("user32.dll")] private static extern bool IsWindowVisible(IntPtr window);
    [DllImport("user32.dll", SetLastError=true)] private static extern bool PostMessage(IntPtr window, uint message, IntPtr word, IntPtr parameter);
    public static bool IsOwnedPopup(IntPtr window, int pid) {
        uint owner; GetWindowThreadProcessId(window, out owner);
        var name = new StringBuilder(128); GetClassName(window, name, name.Capacity);
        return owner == (uint)pid && name.ToString() == "#32768" && IsWindowVisible(window);
    }
    public static IntPtr FindOwnedPopup(int pid) {
        IntPtr found = IntPtr.Zero;
        EnumWindows((window, parameter) => { if (!IsOwnedPopup(window, pid)) return true; found = window; return false; }, IntPtr.Zero);
        return found;
    }
    public static void ActivateFirst(IntPtr window, int pid) {
        foreach (var key in new[] { Tuple.Create(0x100u, 0x28), Tuple.Create(0x101u, 0x28), Tuple.Create(0x100u, 0x0D) }) {
            if (!IsOwnedPopup(window, pid)) throw new InvalidOperationException("Owned native menu closed before keyboard activation.");
            if (!PostMessage(window, key.Item1, (IntPtr)key.Item2, IntPtr.Zero)) throw new System.ComponentModel.Win32Exception(Marshal.GetLastWin32Error());
        }
    }
}
'@
        $itemType = [System.Windows.Automation.PropertyCondition]::new([System.Windows.Automation.AutomationElement]::ControlTypeProperty, [System.Windows.Automation.ControlType]::MenuItem)
        $named = [System.Windows.Automation.PropertyCondition]::new([System.Windows.Automation.AutomationElement]::NameProperty, 'Open image')
        $condition = [System.Windows.Automation.AndCondition]::new($itemType, $named)
        # Compile/load the external automation helper before the app's own
        # watchdog starts. Helper setup must not consume its GUI test budget.
        Write-Output 'Native menu helper prepared before launching the owned application.'
        $process = & $launchNative
        $deadline = [DateTime]::UtcNow.AddSeconds(25)
        $activated = $false
        do {
            $process.Refresh()
            if ($process.HasExited) { throw 'Native library fixture exited before its owned context menu appeared.' }
            $popup = [NativeMenuProbe]::FindOwnedPopup($process.Id)
            if ($popup -ne [IntPtr]::Zero) {
                $menu = [System.Windows.Automation.AutomationElement]::FromHandle($popup)
                $item = $menu.FindFirst([System.Windows.Automation.TreeScope]::Descendants, $condition)
                $pattern = $null
                if ($null -ne $item -and $item.TryGetCurrentPattern([System.Windows.Automation.InvokePattern]::Pattern, [ref]$pattern)) {
                    if (-not [NativeMenuProbe]::IsOwnedPopup($popup, $process.Id)) { throw 'Context menu ownership changed.' }
                    ([System.Windows.Automation.InvokePattern]$pattern).Invoke()
                    Write-Output 'Native Windows menu activated through UIA InvokePattern under its verified owned HWND.'
                } else {
                    [NativeMenuProbe]::ActivateFirst($popup, $process.Id)
                    Write-Output 'Native Windows menu activated with Down/Enter messages addressed only to its verified owned HWND; menu UIA pattern unavailable.'
                }
                $activated = $true
                break
            }
            Start-Sleep -Milliseconds 100
        } while ([DateTime]::UtcNow -lt $deadline)
        if (-not $activated) { throw 'Owned native context-menu popup was not found.' }
    }
    if ($Mode -eq 'web-smoke') {
        # The page is a separate native surface, so only a desktop capture shows it.
        Add-Type -AssemblyName System.Windows.Forms, System.Drawing
        $process = Start-Process -FilePath (Resolve-Path -LiteralPath $Executable).Path -ArgumentList $nativeArguments -RedirectStandardError $errorLog -PassThru
        $screen = [System.Windows.Forms.Screen]::PrimaryScreen.Bounds
        $deadline = [DateTime]::UtcNow.AddSeconds(60)
        while (-not $process.HasExited -and [DateTime]::UtcNow -lt $deadline) {
            $bitmap = [System.Drawing.Bitmap]::new($screen.Width, $screen.Height)
            $graphics = [System.Drawing.Graphics]::FromImage($bitmap)
            $graphics.CopyFromScreen($screen.Location, [System.Drawing.Point]::Empty, $screen.Size)
            $graphics.Dispose()
            if ($Snapshot -and -not $process.HasExited) { $bitmap.Save((Join-Path (Get-Location) $Snapshot)) }
            $bitmap.Dispose()
            Start-Sleep -Milliseconds 700
        }
    }
    if ($null -eq $process) { $process = & $launchNative }
    $limit = if ($Mode -eq 'shutdown-smoke') { 12000 } elseif ($Mode -eq 'offline-smoke') { 75000 } else { 60000 }
    if (-not $process.WaitForExit($limit)) { throw "Native $Mode exceeded $($limit / 1000) seconds." }
    $process.WaitForExit()
    if ($process.ExitCode -ne 0) { throw "Native $Mode failed with exit $($process.ExitCode)." }
    Write-Output "Native $Mode passed with $Renderer."
} finally {
    if ($null -ne $process) {
        $process.Refresh()
        if (-not $process.HasExited) { $process.Kill(); $process.WaitForExit() }
        $process.Dispose()
    }
    if (Test-Path -LiteralPath $errorLog) { Get-Content -LiteralPath $errorLog }
}
