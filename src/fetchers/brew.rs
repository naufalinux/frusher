use serde::Deserialize;
use tokio::sync::mpsc::Sender;
use crate::fetchers::{PackageUpdate, FetcherType, FetchEvent};
use crate::shell::execute_in_brush;

#[derive(Deserialize)]
struct BrewOutdatedV2 {
    formulae: Vec<BrewEntry>,
    casks: Vec<BrewEntry>,
}

#[derive(Deserialize)]
struct BrewEntry {
    name: String,
    installed_versions: Vec<String>,
    current_version: String,
}

/// Locates the brew executable on the system.
/// Linuxbrew's `PATH` entry is normally injected via `eval "$(brew shellenv)"` in
/// an interactive shell's rc file, which a spawned `brush -c "..."` child process
/// will not have sourced, so common install locations are checked explicitly.
pub fn find_brew_path() -> String {
    let mut candidates = vec![
        "/home/linuxbrew/.linuxbrew/bin/brew".to_string(),
        "/usr/local/bin/brew".to_string(),
    ];
    if let Ok(home) = std::env::var("HOME") {
        candidates.insert(1, format!("{home}/.linuxbrew/bin/brew"));
    }
    for path in &candidates {
        if std::path::Path::new(path).exists() {
            return path.clone();
        }
    }
    "brew".to_string()
}

pub async fn run_brew_fetcher(tx: Sender<FetchEvent>) {
    let _ = tx.send(FetchEvent::Progress(FetcherType::Brew, "Checking Homebrew for outdated packages...".to_string())).await;

    let brew_path = find_brew_path();
    let script = format!("{brew_path} outdated --json=v2");

    let output = match execute_in_brush(&script, None).await {
        Ok(out) => out,
        Err(e) => {
            let _ = tx.send(FetchEvent::Failed(FetcherType::Brew, format!("Failed to check Homebrew updates: {e}"))).await;
            return;
        }
    };

    let parsed: BrewOutdatedV2 = match serde_json::from_str(&output) {
        Ok(p) => p,
        Err(e) => {
            let _ = tx.send(FetchEvent::Failed(FetcherType::Brew, format!("Failed to parse Homebrew output: {e}"))).await;
            return;
        }
    };

    let mut updates = Vec::new();
    for entry in parsed.formulae.into_iter().chain(parsed.casks.into_iter()) {
        let update = PackageUpdate {
            source: "Brew".to_string(),
            name: entry.name,
            current_version: entry.installed_versions.last().cloned().unwrap_or_default(),
            target_version: entry.current_version,
            update_type: "Upgrade".to_string(),
        };
        let _ = tx.send(FetchEvent::UpdateFound(update.clone())).await;
        updates.push(update);
    }

    let _ = tx.send(FetchEvent::Finished(FetcherType::Brew, updates)).await;
}
