# RustGovernor Portable v2 / 动态调频便携版

This is a fork of [ArjitSinghLodhi/RustGovernor](https://github.com/ArjitSinghLodhi/RustGovernor), based on upstream commit `f62f54d916fb0ba2d7d48c81149aa863cc3ee756`. Original MIT license and attribution are preserved. The [original README](UPSTREAM-README.md) describes the upstream implementation; **do not use its old installer for this portable version.**

## 改进 / Changes

- Uses two explicitly nominated Windows power plans; does not rewrite settings while running, require administrator privileges, install a service, or change firmware.
- Polls CPU utilization once per second. Two consecutive samples of total busy ≥78% or peak logical-core busy ≥93% select Performance; eight consecutive samples of total busy ≤42% and peak ≤75% select Economy. Intermediate loads retain the current state. Missing CPU data fails open toward Performance.
- Detects saturated single-thread workloads instead of relying solely on average utilization.
- AC-only operation; stops when AC is disconnected or a different power plan is selected externally.
- Single-instance lock, verified PowerSetActiveScheme calls and normal-stop restoration of the original active plan when still owned.
- The portable application is opt-in; it does not register startup tasks itself.

The fixed thresholds were tested on a 4-core/8-thread Intel Core i5-9300H laptop. They are not universal, especially for hybrid P/E-core CPUs or high-core-count systems. On the test machine, the low-load frequency was approximately 0.86–1.33 GHz and sustained single-thread peak approximately 4.01 GHz; frequency readings were estimated via Windows performance counters. No claim is made about universal power savings. Eight policy unit tests passed; manual stop/plan restoration and automatic switching were tested on Windows. No reboot or other hardware validation is implied.

## Build (Windows)

Install the current stable Rust toolchain and a supported Windows linker, then:

```powershell
cargo test --lib --locked
cargo build --release --locked
```

The built executable is `target\release\rust-governor.exe`. Keep it in a user-writable folder with a stable path.

## Configure the two power plans

Use Windows' Power Options or `powercfg /list` to identify the existing Performance plan; choose the plan that normally allows full turbo on your hardware. Make a separate duplicate for Economy. Do not use an aggressive maximum-frequency or maximum-processor-state cap for this example.

Example (AC only; review each setting for your hardware):

```powershell
powercfg /getactivescheme
powercfg /list
# Set these to YOUR actual GUIDs, not sample or another computer's UUIDs.
$high = '<existing performance plan GUID>'
# Run this, then copy the displayed new GUID into $low.
powercfg /duplicatescheme $high
$low = '<new economy plan GUID>'
powercfg /changename $low "RustGovernor Economy"
$cpu = '54533251-82be-4824-96c1-47b60b740d00'
powercfg /setacvalueindex $low $cpu 36687f9e-e3a5-4dbf-b1dc-15eb381c6863 75
powercfg /setacvalueindex $low $cpu PERFBOOSTMODE 3
powercfg /setacvalueindex $low $cpu PROCTHROTTLEMIN 5
powercfg /setacvalueindex $low $cpu PROCTHROTTLEMAX 100
powercfg /setacvalueindex $low $cpu CPMINCORES 25
powercfg /setacvalueindex $low $cpu PROCFREQMAX 0
powercfg /setactive $high
```

If any setting reports an error, inspect `powercfg /aliases` and `powercfg /qh $low` first; settings vary by hardware/Windows version. Keep the original plan unchanged. Battery/DC settings are not modified by the example.

## Run and stop

Use an absolute stop-file path that does not exist. The default duration of 0 runs indefinitely; use 60 for a bounded trial. Try `--dry-run` before enabling live switching.

```powershell
$exe = '<absolute path to rust-governor.exe>'
$stop = '<absolute path to a new stop.flag>'
& $exe --performance $high --economy $low --seconds 60 --stop-file $stop --dry-run
# Once the trial exits, run live:
& $exe --performance $high --economy $low --seconds 0 --stop-file $stop
```

In another PowerShell window, create the same stop file to request a normal exit:

```powershell
New-Item -ItemType File -Path $stop
powercfg /getactivescheme
```

Delete or use a NEW stop-file name before the next run. When the executable exits normally it restores the initial plan if still owned; a crash or force-kill can leave the Economy scheme and a stale `rust-governor.lock`. Verify that the executable is no longer running and verify the lock's ownership before removing or archiving it. Restore the original plan explicitly via `powercfg /setactive $high` if necessary. Do not overwrite an unrelated plan selected by the user.

Optional startup: configure a current-user, limited-privilege Windows Task Scheduler logon trigger that starts the program via a hidden launcher, with an absolute executable path and unique stop-file name. It should refuse duplicate processes, preserve unrelated manual plan changes and recover a previously owned stale lock only after verifying the old process has exited. Do not configure an elevated service or a visible recurring console window.

## Scope and licensing

No device-specific paths, saved power-plan UUIDs, live logs, credentials, task XML, or user telemetry are included. Upstream modules that wrote plans during installation remain in the source history for reference but are no longer referenced by the portable executable. The code retains the upstream MIT license; this fork is not claiming ownership of the upstream project.
