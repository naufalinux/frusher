use std::collections::HashMap;
use tokio::sync::mpsc::Sender;
use crate::fetchers::{PackageUpdate, FetcherType, FetchEvent};
use crate::shell::execute_in_brush;

pub async fn run_flatpak_fetcher(tx: Sender<FetchEvent>) {
    let _ = tx.send(FetchEvent::Progress(FetcherType::Flatpak, "Checking installed Flatpaks...".to_string())).await;

    // 1. Get installed versions
    let list_output = match execute_in_brush("flatpak list --columns=application,version 2>/dev/null", None).await {
        Ok(out) => out,
        Err(e) => {
            let _ = tx.send(FetchEvent::Failed(FetcherType::Flatpak, format!("Failed to list installed Flatpaks: {e}"))).await;
            return;
        }
    };

    let mut installed_versions = HashMap::new();
    for line in list_output.lines().skip(1) {
        let parts: Vec<&str> = line.split_whitespace().collect();
        if parts.len() >= 2 {
            installed_versions.insert(parts[0].to_string(), parts[1].to_string());
        } else if !parts.is_empty() {
            installed_versions.insert(parts[0].to_string(), "unknown".to_string());
        }
    }

    let _ = tx.send(FetchEvent::Progress(FetcherType::Flatpak, "Checking Flatpak updates...".to_string())).await;

    // 2. Get updates list
    let updates_output = match execute_in_brush("flatpak remote-ls --updates 2>/dev/null", None).await {
        Ok(out) => out,
        Err(e) => {
            let _ = tx.send(FetchEvent::Failed(FetcherType::Flatpak, format!("Failed to check Flatpak updates: {e}"))).await;
            return;
        }
    };

    let mut updates = Vec::new();
    for line in updates_output.lines().skip(1) {
        let parts: Vec<&str> = line.split_whitespace().collect();
        // Expected format: Name, Application ID, Version, Branch, Arch
        // Since Name might have spaces (unlikely for short command outputs, but possible),
        // we can identify Application ID as the element containing dots and not being the first if Name has multiple words.
        // Or simpler: let's match the columns.
        if parts.len() >= 3 {
            // Find application ID (the one with reverse-DNS style, e.g. org.gnome...)
            // Normally: parts[0] = Name, parts[1] = Application ID, parts[2] = Version
            let app_id = parts[1].to_string();
            let target_version = parts[2].to_string();
            let current_version = installed_versions.get(&app_id).cloned().unwrap_or_else(|| "unknown".to_string());

            let update = PackageUpdate {
                source: "Flatpak".to_string(),
                name: app_id,
                current_version,
                target_version,
                update_type: "Upgrade".to_string(),
            };
            let _ = tx.send(FetchEvent::UpdateFound(update.clone())).await;
            updates.push(update);
        }
    }

    let _ = tx.send(FetchEvent::Finished(FetcherType::Flatpak, updates)).await;
}
