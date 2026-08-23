# Architecture Planning: Frusher (Fast Rust Update Shell Helper) 🚀

This document details the software architecture, safety design, and execution model for **frusher**, a high-performance Rust command-line tool that concurrently checks for Debian APT, Flatpak, and Homebrew/Linuxbrew package updates using the `brush` shell engine.

---

## 1. 📌 Executive Summary & Architectural Goals

`frusher` is designed to be a safe, concurrent, and highly resilient CLI utility that aggregates pending package updates from Debian's APT system, Flatpak, and Homebrew/Linuxbrew. By orchestrating underlying package manager commands within a sandboxed `brush` shell engine instance, `frusher` ensures strict execution isolation, structured error handling, and terminal-safe asynchronous output stream interception.

### 🎯 Core Objectives
* **Zero-Blocking Concurrency:** Query APT, Flatpak, and Homebrew sources simultaneously using asynchronous task scheduling.
* **Hermetic Subprocess Execution:** Run child shells via `brush` to parse, isolate, and control environmental variables and execution contexts.
* **Low Overhead & Memory Safety:** Guarantee zero dynamic memory bloat and enforce a strict compile-time safety model.

### ⚖️ Architectural Trade-offs
* **Shell Spawning Overhead vs. Portability:** Running commands inside an embedded `brush` interpreter adds a marginal execution overhead compared to direct `fork`/`exec` calls. However, it provides robust cross-distro shell script execution, safety isolation, and predictable environment control.
* **Buffered Streams vs. Real-Time Pipe Tailing:** To parse table outputs reliably, stdout streams are buffered chunk-by-chunk and scanned using regular expressions, trading minor buffering latency for parse correctness.

### 🛡️ Non-Functional Requirements
| Metric / Attribute | Target | Implementation Mechanism |
| :--- | :--- | :--- |
| **Memory Safety** | 100% Safe Rust | `#![forbid(unsafe_code)]` enabled at crate root. |
| **Concurrency Model** | Non-blocking | Tokio runtime with green-threads and message passing. |
| **Max Memory Footprint** | < 25 MB RSS | Strict buffer bounds on command stream interception. |
| **Fault Tolerance** | Isolated Failure | Error boundaries around fetch tasks; partial success rendering. |

---

## 2. 🏗️ High-Level System Architecture

`frusher` follows a decoupled architecture separating CLI parsing, shell orchestration, background execution, stream processing, and rendering.

```mermaid
graph TD
    A[CLI Parser: clap] --> B[Parallel Fetch Manager]
    B --> C[APT Fetch Task]
    B --> D[Flatpak Fetch Task]
    B --> L[Brew Fetch Task]

    subgraph "Shell Execution Layer"
        C --> E[Brush Shell Engine: apt update]
        D --> F[Brush Shell Engine: flatpak update --dry-run]
        L --> M[Brush Shell Engine: brew outdated --json=v2]
    end
    
    E --> G[APT stdout/stderr Stream]
    F --> H[Flatpak stdout/stderr Stream]
    M --> N[Brew stdout/stderr Stream]
    
    G --> I[Output Parser]
    H --> I
    N --> I
    
    I --> J[Aggregation Buffer]
    J --> K[UI Renderer: comfy-table & indicatif]
```

### Component Breakdown
1. **CLI Parser (`clap`):** Entry point. Evaluates flags (e.g., `--json`, `--refresh`, `--timeout`).
2. **Parallel Fetch Manager:** Coordinates concurrent asynchronous tasks via tokio join handles.
3. **Brush Shell Orchestrator:** Instantiates and executes commands inside a sandboxed shell environment, abstracting OS-level execution.
4. **Stream Parsers:** Processes output lines in real-time, extracting package name, current version, and target version. The Brew parser consumes structured JSON (`brew outdated --json=v2`) rather than line-scraping, since Homebrew provides a native machine-readable output mode.
5. **UI Renderer:** Visualizes real-time progress using spinners, and outputs final results in a structured terminal table or raw JSON.

---

## 3. 🛡️ Memory Safety & Concurrency Strategy

To ensure production-grade reliability, `frusher` enforces strict safety boundaries and uses a shared-nothing, message-passing concurrency architecture.

### 🚫 Forbidden Unsafe
The codebase begins with:
```rust
#![forbid(unsafe_code)]
```
This guarantees that memory safety is strictly enforced by the compiler, eliminating the risk of data races, use-after-free, or double-free vulnerabilities.

### 🧵 Async Concurrency & Shared State
* **Task Isolation:** APT, Flatpak, and Brew fetchers run as independent green threads spawned via `tokio::spawn`, each holding a cloned `Sender` handle to one shared bounded channel — adding a new source is a matter of spawning one more task with one more `tx.clone()`, no change to the orchestration primitive itself.
* **Zero Shared Mutability:** Fetchers do not share mutable state. Instead, they communicate with the Aggregation Buffer using bounded Multi-Producer Single-Consumer (`tokio::sync::mpsc`) channels.
* **Backpressure Management:** Channels are bounded to prevent memory exhaustion if a child process produces excessive output.
* **Timeout-Driven Task Cancellation:** `main.rs` collects each spawned fetcher/upgrade task's `JoinHandle` into a `Vec`. If the global `--timeout` elapses before the event loop drains the channel, every handle is explicitly `.abort()`-ed. Combined with `.kill_on_drop(true)` on the `tokio::process::Command`s in `src/shell/mod.rs`, aborting a task drops its in-flight `Child` handle and sends a real kill signal to the underlying `apt-get`/`flatpak`/`brew` subprocess — preventing orphaned package-manager processes (and, for APT, a stuck `dpkg` lock) from outliving the CLI. See `docs/potential-issues.md` for the analysis that motivated this.

```rust
// Actual Channel Event Schema (src/fetchers/mod.rs)
pub enum FetcherType {
    Apt,
    Flatpak,
    Brew,
}

pub enum FetchEvent {
    Progress(FetcherType, String),
    UpdateFound(PackageUpdate),
    Finished(FetcherType, Vec<PackageUpdate>),
    Failed(FetcherType, String),
}
```

---

## 4. 🔄 Parallel Execution & Data Flow

The sequence below outlines the parallel execution loop, showing how privilege escalation is managed safely inside the spawned `brush` subprocess without blocking the async event loop.

```mermaid
sequenceDiagram
    autonumber
    actor User
    participant Main as CLI Main (Tokio)
    participant Channel as MPSC Channel
    participant APT as APT Fetch Task (Brush)
    participant FP as Flatpak Fetch Task (Brush)
    participant BR as Brew Fetch Task (Brush)
    participant UI as UI Render Loop

    User->>Main: Execute frusher update
    Main->>Channel: Initialize bounded channel
    Main->>UI: Start progress spinners
    Main->>APT: tokio::spawn (Execute in Brush)
    Main->>FP: tokio::spawn (Execute in Brush)
    Main->>BR: tokio::spawn (Execute in Brush)
    
    activate APT
    activate FP
    activate BR
    
    APT->>APT: Request credentials if needed (sudo -S)
    APT->>Channel: Send FetchEvent::Progress(Apt, "APT updating...")
    FP->>Channel: Send FetchEvent::Progress(Flatpak, "Flatpak checking...")
    BR->>Channel: Send FetchEvent::Progress(Brew, "Brew checking outdated...")
    
    APT->>Channel: Send FetchEvent::UpdateFound(apt_pkg)
    FP->>Channel: Send FetchEvent::UpdateFound(fp_pkg)
    BR->>Channel: Send FetchEvent::UpdateFound(brew_pkg)
    
    APT->>Channel: Send FetchEvent::Finished(Apt, [...])
    deactivate APT
    FP->>Channel: Send FetchEvent::Finished(Flatpak, [...])
    deactivate FP
    BR->>Channel: Send FetchEvent::Finished(Brew, [...])
    deactivate BR
    
    Channel->>Main: Stream events
    Main->>UI: Update TTY outputs dynamically
    Main->>User: Display consolidated update tables
```

### Sudo Privilege Escalation inside Brush
Since `apt update` requires root privileges, `frusher` provides a secure delegation mechanism:
* **Interactive Option:** If run in an interactive TTY, `sudo` prompts the user via stderr, which is piped through to the TTY.
* **Non-Interactive Delegation:** `frusher` can optionally read from a user-supplied file descriptor or environment variable (e.g., passing `-S` to `sudo` to read from stdin via a secure memory buffer).
* **Brew Requires No Escalation:** Homebrew/Linuxbrew must never run as root — it refuses to operate under `sudo`/UID 0 by design. The Brew fetcher and upgrade tasks therefore carry no `PrivilegeMode` parameter at all. If `frusher` itself is invoked via `sudo`, the Brew subprocess inherits UID 0 and Homebrew will reject the operation; this surfaces as a normal `FetchEvent::Failed(Brew, ...)`, isolated from APT/Flatpak exactly like any other per-source failure.

### Parallel Upgrade Execution Strategy
When executing upgrades via `frusher --upgrade`, all three package upgrades are run concurrently:
1. **APT Upgrade:** Runs `DEBIAN_FRONTEND=noninteractive sudo -S apt-get upgrade -y -o Dpkg::Options::="--force-confdef" -o Dpkg::Options::="--force-confold"`. This ensures package maintainer default configuration options are chosen and keeps execution completely non-blocking.
2. **Flatpak Upgrade:** Runs `flatpak update -y` concurrently.
3. **Brew Upgrade:** Runs `brew update && brew upgrade` concurrently, using the same `find_brew_path()`-resolved binary as the fetch task.
4. **Log Multiplexing:** All command outputs are intercepted in real-time. If `--verbose` is specified, lines are printed directly with `[APT]`, `[Flatpak]`, and `[Brew]` source prefixes. Otherwise, outputs are buffered in memory and the last 15 lines are output only if a task reports a failure.

---


## 5. 📦 Crate Ecosystem & Directory Structure

### Selected Crates
* `tokio` (features = `["rt-multi-thread", "macros", "sync", "process"]`): Async runtime.
* `clap` (features = `["derive", "env"]`): Declarative command-line argument parser.
* `indicatif`: Multi-spinner progress reporting for async workflows.
* `comfy-table`: Beautiful, automatic terminal grid layout generation.
* `miette`: Rich diagnostic and error reporting.

All direct and transitive crate dependencies, plus the external runtime tools (`apt`, `flatpak`, `brew`, `brush`), are audited in [`docs/dependency-licenses.md`](docs/dependency-licenses.md) — no proprietary or closed-source software is used anywhere in this project.

### `brush` Execution Model: Out-of-Process Subprocess

`frusher` does **not** link `brush` as an in-process Rust library. Instead, `src/shell/mod.rs` invokes a standalone `brush` executable as a child process via `tokio::process::Command` (a thin async wrapper over `std::process::Command`), communicating over `stdin`/`stdout`/`stderr` pipes rather than a linked API. This keeps the `brush` engine version-independent of `frusher`'s own build and lets it be swapped or upgraded without recompiling `frusher`.

#### Binary Resolution Fallback Hierarchy
`find_brush_path()` resolves the `brush` executable by checking candidates in strict sequential order, returning the first one that exists on disk:

1. `/home/gnu/.cargo/bin/brush`
2. `/usr/local/bin/brush`
3. `/usr/bin/brush`
4. System `$PATH` lookup (bare `brush`, resolved by the OS at spawn time)

**Future Design Rule:** Should a `brush` library crate later be added as a `Cargo.toml` dependency (re-introducing an in-process option), it must be wired in strictly as the **last-resort fallback** — attempted only after all four external-binary steps above fail to resolve an executable. It must not preempt or reorder the existing subprocess-first resolution.

### Directory Layout
```text
frusher/
├── Cargo.toml
├── ARCHITECTURE.md          # This planning document
└── src/
    ├── main.rs              # Application entry point & Tokio runtime setup
    ├── cli.rs               # Command Line Options definition via clap
    ├── error.rs             # Error types and diagnostics using miette
    ├── fetchers/
    │   ├── mod.rs           # Shared types: PackageUpdate, FetcherType, FetchEvent
    │   ├── apt.rs           # APT parser & brush executor
    │   ├── flatpak.rs       # Flatpak dry-run parser & brush executor
    │   ├── brew.rs          # Homebrew/Linuxbrew JSON parser, brush executor & binary resolution
    │   └── upgrade.rs       # Parallel upgrade executor (APT, Flatpak, and Brew)
    ├── shell/
    │   ├── mod.rs           # Brush runtime interface wrapper
    │   └── credentials.rs   # Secure password memory buffers for sudo
    └── ui/
        ├── mod.rs           # Event-driven UI coordinator
        └── theme.rs         # Palette, spinner definitions, & ASCII headers
```

---

## 6. 🔐 Security Model, Escalation & Error Isolation

### Command Injection Prevention
Because `frusher` uses `brush` to interpret shell tasks:
* System command execution avoids raw string concatenation of user-provided arguments.
* Commands are parameterized and executed as static vectors inside `brush`'s execution context.

### Fault & Error Isolation
* A panic or failure in the APT stream (e.g., due to a broken repository) does not abort the Flatpak or Brew worker tasks, and vice versa — each of the three fetchers is an independently spawned task communicating only through the shared channel.
* The aggregation buffer stores errors inside a `Result<Vec<PackageUpdate>, FetchError>` layout per fetcher. The CLI will display the successful updates alongside a warning indicating which provider failed. This is what allows Brew to fail cleanly (e.g., not installed, or rejected due to running as root) while APT and Flatpak results still render normally.

---

## 7. 📊 CLI UX & Terminal Output Design

### Active Check Phase (Spinners)
```text
 ⚙️  Retrieving update lists...
 ⠋ [00:02] APT: Reading system package lists...
 ⠙ [00:02] Flatpak: Fetching flathub updates...
 ⠹ [00:02] Brew: Checking Homebrew for outdated packages...
```

### Result Summary (Output Table)
```text
🚀 15 Updates Available:

+---------+--------------------------+-----------------+-----------------+---------+
| Source  | Package Name             | Current Version | Target Version  | Type    |
+---------+--------------------------+-----------------+-----------------+---------+
| APT     | curl                     | 7.88.1-10       | 7.88.1-10+deb12 | Security|
| APT     | build-essential          | 12.9            | 12.10           | Upgrade |
| Flatpak | org.gimp.GIMP            | 2.10.34         | 2.10.36         | Feature |
| Flatpak | org.videolan.VLC         | 3.0.18          | 3.0.20          | Bugfix  |
| Brew    | glab                     | 1.36.0          | 1.37.0          | Upgrade |
+---------+--------------------------+-----------------+-----------------+---------+

✨ Run 'sudo apt upgrade && flatpak update && brew upgrade' to apply updates.
```
