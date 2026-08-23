# frusher 🚀

```
  __                _
 / _|_ __ _   _ ___| |__   ___ _ __
| |_| '__| | | / __| '_ \ / _ \ '__|
|  _| |  | |_| \__ \ | | |  __/ |
|_| |_|   \__,_|___/_| |_|\___|_|
```

**F**ast **R**ust-native **U**pdate **S**hell **H**elper, for **E**fficient **R**efresh

a concurrent CLI that checks for Debian GNU+Linux APT, Flatpak, and Homebrew/Linuxbrew package updates, and can apply them, using an external [`brush`](https://github.com/reubeno/brush) shell process for command execution.

*Keep packages **F**resh with **RU**st and bru**SH** - making Gen-Z's life **E**asie**R***

See [ARCHITECTURE.md](ARCHITECTURE.md) for the full design.

**🧢 Built by-&-for: Gen-Z, 🐧 On-top-of & optimized-for: Debian Sid**

*Just kidding, every gen and everyone has the FREEDOM to use, audit, share, and modify it under GNU GPL Btw... 🫡*

## ✨ Features

- 🔀 Checks APT, Flatpak, and Homebrew/Linuxbrew for pending updates concurrently (Tokio async tasks).
- 📊 Renders results as a terminal table (`comfy-table`) or JSON.
- ⬆️ Optional `--upgrade` mode applies APT, Flatpak, and Brew upgrades in parallel.
- 🛡️ `#![forbid(unsafe_code)]` — 100% safe Rust.
- ⏱️ Timing out (`--timeout`) actually kills in-flight package-manager subprocesses instead of orphaning them — see [`docs/potential-issues.md`](docs/potential-issues.md).

## 🗺️ Architecture Overview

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

See [ARCHITECTURE.md](ARCHITECTURE.md) for the full design, including the concurrency and privilege-escalation sequence diagrams.

## 📋 Requirements

- 🦀 **Rust toolchain** (edition 2021):

  ```sh
  curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh
  ```

- 🖥️ **`brush` executable** ([reubeno/brush](https://github.com/reubeno/brush)) — install via `cargo` (crate name `brush-shell`, binary name `brush`):

  ```sh
  cargo install brush-shell
  ```

  `frusher` looks for it at:
  1. `/home/gnu/.cargo/bin/brush`
  2. `/usr/local/bin/brush`
  3. `/usr/bin/brush`
  4. Falls back to `$PATH` lookup

- 📦 **APT** — ships by default on Debian/Ubuntu; if missing:

  ```sh
  sudo apt update && sudo apt install apt
  ```

- 📱 **Flatpak** (optional, only needed for Flatpak update checks/upgrades):

  ```sh
  sudo apt install flatpak
  ```

- 🍺 **Homebrew/Linuxbrew** (optional, only needed for Brew update checks/upgrades):

  ```sh
  /bin/bash -c "$(curl -fsSL https://raw.githubusercontent.com/Homebrew/install/HEAD/install.sh)"
  ```

  `frusher` looks for the `brew` binary at:
  1. `/home/linuxbrew/.linuxbrew/bin/brew`
  2. `$HOME/.linuxbrew/bin/brew`
  3. `/usr/local/bin/brew`
  4. Falls back to `$PATH` lookup

  ⚠️ Homebrew refuses to run as root — if `frusher` is invoked via `sudo`, the Brew check/upgrade will fail on its own without affecting APT or Flatpak results.

- 🧩 **Rust crate dependencies** (`tokio`, `clap`, `indicatif`, `comfy-table`, `miette`, `regex`, `thiserror`, `rpassword`, `serde`, `serde_json`) — fetched and built automatically by Cargo, no manual install needed:

  ```sh
  cargo fetch
  ```

## 🔨 Build

```sh
cargo build --release
```

The binary is produced at `target/release/frusher`.

## ⚙️ Usage

```sh
frusher [OPTIONS]
```

| Flag | Description |
| --- | --- |
| `-j`, `--json` | Output results in JSON format |
| `-t`, `--timeout <TIMEOUT>` | Timeout for fetch tasks in seconds (default: `30`) |
| `--no-sudo` | Check APT updates without sudo (skips repository refresh) |
| `-u`, `--upgrade` | Apply upgrades for APT, Flatpak, and Brew packages |
| `-v`, `--verbose` | Show real-time stdout/stderr from the `brush` subprocess |
| `-h`, `--help` | Print help |
| `-V`, `--version` | Print version |

### 💡 Examples

Check for updates without root (skips `apt update` repository refresh):

```sh
frusher --no-sudo
```

Check for updates, refreshing repositories via `sudo`:

```sh
frusher
```

Get machine-readable output:

```sh
frusher --json --no-sudo
```

Apply all available APT, Flatpak, and Brew upgrades, streaming subprocess output:

```sh
frusher --upgrade --verbose
```

## 📜 License

Licensed under the [GNU General Public License v3.0](LICENSE) (GPL-3.0).

See [`docs/dependency-licenses.md`](docs/dependency-licenses.md) for a full audit of all Rust crate and runtime tool dependency licenses — no proprietary/closed-source software is used anywhere in this project.
