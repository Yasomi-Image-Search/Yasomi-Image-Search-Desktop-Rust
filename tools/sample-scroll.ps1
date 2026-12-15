$ErrorActionPreference = 'Stop'
$output = Join-Path (Get-Location) 'docs/benchmarks/ci-scroll-windows-software.json'
New-Item -ItemType Directory -Force -Path (Split-Path -Parent $output) | Out-Null
$env:SLINT_BACKEND = 'winit-software'
$samples = [Collections.Generic.List[object]]::new()
$watch = [Diagnostics.Stopwatch]::StartNew()
$process = Start-Process -FilePath (Resolve-Path -LiteralPath 'target/release/yasomi-desktop.exe').Path -ArgumentList @('--browsing-smoke','--extended-browsing','--no-system-fonts','--snapshot','docs/screenshots/ci-browsing-long.png','--render-observation','docs/benchmarks/ci-scroll-windows-software.render.json') -PassThru -WindowStyle Hidden
try {
    while (-not $process.HasExited) {
        $process.Refresh()
        if ($watch.Elapsed.TotalSeconds -gt 370) { throw 'Owned synthetic scrolling process exceeded 370 seconds' }
        if (-not $process.HasExited) {
            $samples.Add([ordered]@{elapsed_ms=$watch.Elapsed.TotalMilliseconds; working_set_bytes=$process.WorkingSet64; cpu_ms=$process.TotalProcessorTime.TotalMilliseconds})
        }
        Start-Sleep -Milliseconds 200
    }
    $process.WaitForExit()
    if ($process.ExitCode -ne 0) { throw "Synthetic scrolling exited $($process.ExitCode)" }
} finally {
    if (-not $process.HasExited) { $process.Kill(); $process.WaitForExit() }
    [ordered]@{
        schema_version=1
        workload_id='yasomi-native-synthetic-scroll-v1'
        source_commit=(git rev-parse HEAD)
        renderer='winit-software'
        exit_code=$process.ExitCode
        elapsed_ms=$watch.Elapsed.TotalMilliseconds
        samples=$samples
        definitions='App PID working set and CPU approximately every 200ms; not GPU memory. 240 synthetic records, 3000 actual content-y changes at 100ms steps. Not live/network endurance or hardware performance.'
    } | ConvertTo-Json -Depth 6 | Set-Content -LiteralPath $output -Encoding utf8
}
if ($samples.Count -lt 1000) { throw 'Extended sampling did not cover the expected workload' }
