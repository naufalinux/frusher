use tokio::sync::mpsc::Sender;
use regex::Regex;
use crate::fetchers::{PackageUpdate, FetcherType, FetchEvent};
use crate::shell::{execute_in_brush, PrivilegeMode};

pub async fn run_apt_fetcher(
    privilege_mode: PrivilegeMode,
    tx: Sender<FetchEvent>,
) {
    let _ = tx.send(FetchEvent::Progress(FetcherType::Apt, "Updating APT cache...".to_string())).await;

    // 1. Run apt-get update if allowed
    match privilege_mode {
        PrivilegeMode::DirectRoot => {
            let res = execute_in_brush("apt-get update -y -q", None).await;
            if let Err(e) = res {
                let _ = tx.send(FetchEvent::Failed(FetcherType::Apt, format!("APT update failed: {e}"))).await;
                return;
            }
        }
        PrivilegeMode::PasswordlessSudo => {
            let res = execute_in_brush("sudo -n apt-get update -y -q", None).await;
            if let Err(e) = res {
                let _ = tx.send(FetchEvent::Failed(FetcherType::Apt, format!("APT update failed: {e}"))).await;
                return;
            }
        }
        PrivilegeMode::PasswordSudo(ref pwd) => {
            let res = execute_in_brush("sudo -S apt-get update -y -q", Some(pwd)).await;
            if let Err(e) = res {
                let _ = tx.send(FetchEvent::Failed(FetcherType::Apt, format!("APT update failed: {e}"))).await;
                return;
            }
        }
        PrivilegeMode::None => {
            // Cannot update cache, skip and try list only
        }
    }


    let _ = tx.send(FetchEvent::Progress(FetcherType::Apt, "Reading upgradable packages...".to_string())).await;

    // 2. Read upgradable packages
    let output = match execute_in_brush("apt list --upgradable 2>/dev/null", None).await {
        Ok(out) => out,
        Err(e) => {
            let _ = tx.send(FetchEvent::Failed(FetcherType::Apt, format!("Failed to read upgradable packages: {e}"))).await;
            return;
        }
    };

    let mut updates = Vec::new();
    // Regex for parsing apt list --upgradable
    // Example: curl/stable-security,now 7.88.1-10+deb12u1 amd64 [upgradable from: 7.88.1-10]
    let re = Regex::new(r"^([^/\s]+)/[^\s]+\s+([^\s]+)\s+[^\s]+\s+\[upgradable from:\s+([^\]]+)\]").unwrap();

    for line in output.lines() {
        if let Some(caps) = re.captures(line) {
            let name = caps.get(1).unwrap().as_str().to_string();
            let target_version = caps.get(2).unwrap().as_str().to_string();
            let current_version = caps.get(3).unwrap().as_str().to_string();
            
            let is_security = line.contains("security") || name.contains("security");
            let update_type = if is_security { "Security" } else { "Upgrade" }.to_string();

            let update = PackageUpdate {
                source: "APT".to_string(),
                name,
                current_version,
                target_version,
                update_type,
            };
            let _ = tx.send(FetchEvent::UpdateFound(update.clone())).await;
            updates.push(update);
        }
    }

    let _ = tx.send(FetchEvent::Finished(FetcherType::Apt, updates)).await;
}
