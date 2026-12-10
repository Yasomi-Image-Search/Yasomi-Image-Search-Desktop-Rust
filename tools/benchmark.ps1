param([string]$Executable = 'target/release/yasomi-desktop.exe', [string]$Output = 'docs/benchmarks/windows-software.json')
$ErrorActionPreference = 'Stop'
$binary = (Resolve-Path -LiteralPath $Executable).Path
$destination = [IO.Path]::GetFullPath((Join-Path (Get-Location) $Output))
New-Item -ItemType Directory -Force -Path (Split-Path -Parent $destination) | Out-Null
$metrics = [IO.Path]::ChangeExtension($destination, '.application.json')
$env:SLINT_BACKEND = 'winit-software'
$watch = [Diagnostics.Stopwatch]::StartNew()
$process = Start-Process -FilePath $binary -ArgumentList @('--live-smoke','--metrics',('"{0}"' -f $metrics)) -PassThru -WindowStyle Hidden
$windowMs = $null
$workingSet = 0L
$cpuMs = 0.0
try { while (-not $process.HasExited) {
    $process.Refresh()
    if ($null -eq $windowMs -and $process.MainWindowHandle -ne 0) { $windowMs = $watch.ElapsedMilliseconds }
    $workingSet = [Math]::Max($workingSet, $process.WorkingSet64)
    $cpuMs = $process.TotalProcessorTime.TotalMilliseconds
    Start-Sleep -Milliseconds 20
    if ($watch.Elapsed.TotalSeconds -gt 65) { throw 'Benchmark exceeded the native smoke watchdog; inspect the process before retrying.' }
} } finally {
    $process.Refresh()
    if (-not $process.HasExited) { $process.Kill(); $process.WaitForExit() }
}
$process.WaitForExit()
$watch.Stop()
if ($process.ExitCode -ne 0) { throw "Native smoke exited with code $($process.ExitCode)" }
[ordered]@{
    renderer = 'winit-software'
    workload = 'Openverse moon: safe first-page search (20), thumbnail, viewer, favorite, collection, permitted original download, backup export/restore, local history'
    workload_id = 'yasomi-openverse-moon-full-v1'
    metric_schema_version = 2
    metric_definitions = [ordered]@{
        os_window_handle_ready_ms = 'first observed nonzero OS window handle, relative to process launch; not first paint'
        total_workload_ms = 'process launch through awaited successful complete workflow exit, including network and controller settle waits'
        sampled_peak_working_set_bytes = 'maximum process working set observed at approximately 20ms intervals; not GPU memory'
        sampled_cpu_ms = 'process total CPU time at successful exit'
        application = 'application boundaries are defined in application.metric_definitions; historical decoded thumbnail timing is not a bytes-arrival comparison'
    }
    executable = $binary
    source_commit = (git rev-parse HEAD)
    runner_os = $env:RUNNER_OS
    os_window_handle_ready_ms = $windowMs
    total_workload_ms = $watch.ElapsedMilliseconds
    sampled_peak_working_set_bytes = $workingSet
    sampled_cpu_ms = $cpuMs
    application = (Get-Content -LiteralPath $metrics -Raw | ConvertFrom-Json)
    caveats = 'One measured run on the identified host/runner. Memory/CPU sampled every 20ms, not GPU memory. Network latency is variable. Event-loop readiness is not first-paint timing.'
} | ConvertTo-Json -Depth 6 | Set-Content -LiteralPath $destination -Encoding utf8
Get-Content -LiteralPath $destination
