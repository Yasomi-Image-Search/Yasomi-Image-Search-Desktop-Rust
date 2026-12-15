"""Hosted Linux-only, app-process resource samples during real scene scrolling."""
import json
import os
import pathlib
import subprocess
import time

output = pathlib.Path("docs/benchmarks/ci-scroll-linux-software.json")
output.parent.mkdir(parents=True, exist_ok=True)
started = time.monotonic()
samples = []
command = ["./target/release/yasomi-desktop", "--browsing-smoke",
           "--extended-browsing", "--no-system-fonts", "--snapshot",
           "docs/screenshots/ci-browsing-long.png", "--render-observation",
           "docs/benchmarks/ci-scroll-linux-software.render.json"]
environment = dict(os.environ, SLINT_BACKEND="winit-software")
process = subprocess.Popen(command, env=environment)
try:
    while process.poll() is None:
        if time.monotonic() - started > 370:
            raise TimeoutError("Owned synthetic scrolling process exceeded 370 seconds")
        try:
            status = pathlib.Path(f"/proc/{process.pid}/status").read_text()
            rss = next(int(line.split()[1]) * 1024 for line in status.splitlines()
                       if line.startswith("VmRSS:"))
            # comm can contain spaces/parentheses; fields after its final ')'.
            fields = pathlib.Path(f"/proc/{process.pid}/stat").read_text().rsplit(")", 1)[1].split()
            cpu_ms = (int(fields[11]) + int(fields[12])) * 1000 / os.sysconf("SC_CLK_TCK")
            samples.append({"elapsed_ms": (time.monotonic()-started)*1000,
                            "resident_bytes": rss, "cpu_ms": cpu_ms})
        except (FileNotFoundError, ProcessLookupError, StopIteration):
            pass
        time.sleep(0.2)
    if process.wait() != 0:
        raise RuntimeError(f"Synthetic scrolling exited {process.returncode}")
finally:
    if process.poll() is None:
        process.kill()
        process.wait()
    output.write_text(json.dumps({
        "schema_version": 1,
        "workload_id": "yasomi-native-synthetic-scroll-v1",
        "source_commit": subprocess.check_output(["git", "rev-parse", "HEAD"], text=True).strip(),
        "renderer": "winit-software",
        "exit_code": process.returncode,
        "elapsed_ms": (time.monotonic()-started)*1000,
        "samples": samples,
        "definitions": "App PID only, /proc VmRSS and CPU ticks approximately every 200ms; excludes Xvfb and GPU memory. 240 synthetic records, 3000 actual content-y changes at 100ms steps. Not live/network endurance or hardware performance.",
    }, indent=2))
assert len(samples) >= 1000, "Extended sampling did not cover the expected workload"
