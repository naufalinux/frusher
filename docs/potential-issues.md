# Potential Issues: Fully Parallel APT / Flatpak / Brew Execution

> **Status: Finding #1 fixed.** This document originally analyzed risks only. Finding #1 (the
> most severe: orphaned subprocesses on timeout) has since been implemented — see the
> "Recommendation" section below. Findings #2–#5 and the two originally-proposed mitigations
> (process priority ordering, staggered start delay) remain analysis only.

## Summary

`frusher` checks/upgrades APT, Flatpak, and Brew fully in parallel: three bare `tokio::spawn`
tasks share one bounded `mpsc::channel<FetchEvent>` (`src/main.rs:84-112`). This is safe from
cross-package-manager lock contention — the three tools never touch the same lock files or state
stores — but there is one serious, already-present gap (subprocesses can outlive the CLI process
on timeout) and a few lower-severity risks that only show up on constrained or unusual machines.

## Findings

### 1. Timeout does not stop in-flight subprocesses (most serious) — ✅ Fixed

- **Where:** `src/main.rs:152-155` wraps `tokio::time::timeout(timeout_duration, event_loop)`
  around only the *receiver* loop — not the `tokio::spawn`-ed fetcher/upgrade tasks spawned at
  `src/main.rs:84-112`.
- **Why it happens:** when the timeout fires, `errors.push(...)` runs and `main()` proceeds to
  print results and return — but the spawned tasks are never cancelled. Compounding this,
  `grep -n "kill_on_drop" src/shell/mod.rs` finds no matches: neither `execute_in_brush` nor
  `execute_and_stream_in_brush` sets `.kill_on_drop(true)` on their `tokio::process::Command`, so
  even if the driving Rust future were dropped, the OS-level child process (`brush`, and
  transitively `apt-get`/`flatpak`/`brew`) keeps running.
- **When it bites you:** a slow mirror, a stalled `brew update` git fetch, or a large
  `apt-get upgrade` that legitimately needs more than `--timeout` seconds. The CLI reports
  "Operation timed out" and exits, but the real upgrade process is now an orphan running
  unsupervised with no further log output. For APT specifically, this can leave
  `/var/lib/dpkg/lock-frontend` held until the orphaned process finishes (or hangs indefinitely),
  silently blocking every subsequent `apt`/`dpkg` command on the machine with no indication why.
- **Fix applied:** `src/shell/mod.rs` now sets `.kill_on_drop(true)` on both `Command` builders
  (`execute_in_brush` and `execute_and_stream_in_brush`). `src/main.rs` now collects each spawned
  fetcher/upgrade task's `JoinHandle` into a `Vec`, and on timeout calls `.abort()` on all of them
  before returning. Aborting drops each task's future at its next await point, which drops the
  local `Child` handle and — thanks to `kill_on_drop` — sends a kill signal to the real OS process
  instead of leaving it orphaned. Verified with repeated `--timeout 1` runs: after a timeout fires
  (message: "Operation timed out after N seconds. Aborting in-flight tasks."), `ps aux` shows no
  lingering `apt-get`/`flatpak`/`brew` processes.

### 2. Resource contention on constrained machines

- **Why it happens:** all three subprocess trees start at the same instant — dpkg + APT's network
  fetch, Flatpak's OSTree/network fetch, and Brew's Ruby interpreter plus git/tap fetch all compete
  for CPU, RAM, and disk I/O simultaneously.
- **When it bites you:** low-core-count or low-RAM machines (small VPS instances, older ARM boards,
  containers with tight cgroup limits) can see contention-driven thrashing that makes the parallel
  run *slower* in wall-clock terms than running the three sequentially — undercutting the tool's
  "fast" premise — and increases OOM-killer risk on very tight-RAM boxes.

### 3. Network contention on constrained/shaped connections

- **Why it happens:** three simultaneous outbound update checks (Debian mirror, Flathub, Homebrew
  API/taps) fire at once.
- **When it bites you:** restrictive corporate proxies with per-client connection-count limits, or
  low-bandwidth/satellite links, can see all three requests slow down or fail together instead of
  degrading gracefully one at a time.

### 4. Homebrew's own environment assumptions

- **Where:** `src/fetchers/brew.rs`'s `find_brew_path()` resolves the `brew` *binary* directly by
  checking known install paths, bypassing the `eval "$(brew shellenv)"` step Homebrew normally
  expects an interactive shell to have run (which sets `HOMEBREW_PREFIX`, `PATH`, `MANPATH`, etc.).
- **When it bites you:** `brew outdated --json=v2` works fine without that environment (verified in
  testing), but more elaborate operations like `brew upgrade` — which may need compilers or build
  dependencies resolved via Homebrew's own environment — could behave inconsistently on machines
  with non-standard installs (e.g. group-shared multi-user Linuxbrew setups) that rely on those env
  vars being present.

### 5. Multi-instance lock contention (not cross-package-manager, but worth noting)

- **Why it happens:** if a user runs `frusher --upgrade` in two terminals at once, both spawn
  independent `apt-get upgrade` processes competing for the same dpkg lock.
- **When it bites you:** a real, reproducible failure mode — though not unique to `frusher`'s
  parallel design; plain `apt` has the same issue when invoked twice concurrently.

### 6. What is *not* a real risk

APT, Flatpak, and Brew use entirely separate lock files and state stores (`/var/lib/dpkg/*` vs.
`~/.local/share/flatpak` vs. `~/.cache/Homebrew` + `/home/linuxbrew`), so there is **no**
cross-package-manager file-lock contention between the three sources today. Sudo-password handling
is also not a race: only APT ever needs a credential (`shell::PrivilegeMode`), and it's resolved
once, sequentially, *before* any tasks are spawned (`src/main.rs:34-73`).

## Evaluated mitigations (as proposed)

### Process priority: APT > Flatpak > Brew (via `nice`/`ionice`)

Reasonable and cheap to add — prefix the scripts passed to `execute_in_brush`/
`execute_and_stream_in_brush` with `nice -n <N>`. The ordering is defensible: APT carries security
updates, so deprioritizing Flatpak/Brew under CPU contention is sound. **However, this does not
address Finding #1**, the most severe risk found — it only helps with Finding #2 (resource
contention), and only under CPU pressure specifically, not I/O or network pressure.

### 1-second staggered start delay between spawns

Cheap and directly mitigates Findings #2 and #3 by smoothing the "thundering herd" of three
simultaneous heavy operations into a gentler ramp-up, at the cost of ~2 seconds of added
wall-clock time in the worst case (three sources × 1s stagger). This is reasonable default-on
behavior for a tool that's meant to run unattended or in scripts, though it slightly undercuts the
"Zero-Blocking Concurrency" objective stated in `ARCHITECTURE.md` §1 — worth a one-line tradeoff
note in that doc if this is implemented later.

## Recommendation (priority order)

1. **✅ Done — Fix the timeout/orphan-process gap (Finding #1).** Implemented via
   `.kill_on_drop(true)` in `src/shell/mod.rs` plus tracked/aborted `JoinHandle`s in `src/main.rs`
   (see Finding #1 above for details and verification).
2. **1-second staggered start delay — easy, mitigates real contention (Findings #2/#3).** Not yet
   implemented.
3. **`nice`-based priority ordering APT > Flatpak > Brew — easy, sound ordering, lower urgency**
   since it only covers CPU contention and doesn't touch the top issue. Not yet implemented.

Items 2–3 remain a backlog to revisit explicitly.
