use tokio::sync::mpsc::Sender;
use crate::fetchers::brew::find_brew_path;
use crate::fetchers::{FetcherType, FetchEvent};
use crate::shell::{execute_and_stream_in_brush, PrivilegeMode};

pub async fn run_apt_upgrade(
    privilege_mode: PrivilegeMode,
    verbose: bool,
    tx: Sender<FetchEvent>,
) {
    let _ = tx.send(FetchEvent::Progress(FetcherType::Apt, "Starting APT upgrade...".to_string())).await;

    let (script_upgrade, script_dist, stdin_data) = match privilege_mode {
        PrivilegeMode::DirectRoot => (
            "export DEBIAN_FRONTEND=noninteractive; apt-get upgrade -y -o Dpkg::Options::=\"--force-confdef\" -o Dpkg::Options::=\"--force-confold\"",
            "export DEBIAN_FRONTEND=noninteractive; apt-get dist-upgrade -y -o Dpkg::Options::=\"--force-confdef\" -o Dpkg::Options::=\"--force-confold\"",
            None,
        ),
        PrivilegeMode::PasswordlessSudo => (
            "export DEBIAN_FRONTEND=noninteractive; sudo -n apt-get upgrade -y -o Dpkg::Options::=\"--force-confdef\" -o Dpkg::Options::=\"--force-confold\"",
            "export DEBIAN_FRONTEND=noninteractive; sudo -n apt-get dist-upgrade -y -o Dpkg::Options::=\"--force-confdef\" -o Dpkg::Options::=\"--force-confold\"",
            None,
        ),
        PrivilegeMode::PasswordSudo(ref pwd) => (
            "export DEBIAN_FRONTEND=noninteractive; sudo -S apt-get upgrade -y -o Dpkg::Options::=\"--force-confdef\" -o Dpkg::Options::=\"--force-confold\"",
            "export DEBIAN_FRONTEND=noninteractive; sudo -S apt-get dist-upgrade -y -o Dpkg::Options::=\"--force-confdef\" -o Dpkg::Options::=\"--force-confold\"",
            Some(pwd.as_str()),
        ),
        PrivilegeMode::None => {
            let _ = tx.send(FetchEvent::Failed(FetcherType::Apt, "Cannot perform APT upgrade without sudo/root access.".to_string())).await;
            return;
        }
    };
    
    let res = execute_and_stream_in_brush(script_upgrade, stdin_data, "APT", verbose).await;
    match res {
        Ok(has_kept_back) => {
            if has_kept_back {
                let _ = tx.send(FetchEvent::Progress(FetcherType::Apt, "Kept-back packages detected. Resolving via dist-upgrade...".to_string())).await;
                let res_dist = execute_and_stream_in_brush(script_dist, stdin_data, "APT", verbose).await;
                match res_dist {
                    Ok(_) => {
                        let _ = tx.send(FetchEvent::Finished(FetcherType::Apt, Vec::new())).await;
                    }
                    Err(e) => {
                        let _ = tx.send(FetchEvent::Failed(FetcherType::Apt, format!("APT dist-upgrade failed: {e}"))).await;
                    }
                }
            } else {
                let _ = tx.send(FetchEvent::Finished(FetcherType::Apt, Vec::new())).await;
            }
        }
        Err(e) => {
            let _ = tx.send(FetchEvent::Failed(FetcherType::Apt, format!("APT upgrade failed: {e}"))).await;
        }
    }
}



pub async fn run_flatpak_upgrade(verbose: bool, tx: Sender<FetchEvent>) {
    let _ = tx.send(FetchEvent::Progress(FetcherType::Flatpak, "Starting Flatpak upgrade...".to_string())).await;

    let script = "flatpak update -y";
    
    let res = execute_and_stream_in_brush(script, None, "Flatpak", verbose).await;
    match res {
        Ok(_) => {
            let _ = tx.send(FetchEvent::Finished(FetcherType::Flatpak, Vec::new())).await;
        }
        Err(e) => {
            let _ = tx.send(FetchEvent::Failed(FetcherType::Flatpak, format!("Flatpak upgrade failed: {e}"))).await;
        }
    }
}

pub async fn run_brew_upgrade(verbose: bool, tx: Sender<FetchEvent>) {
    let _ = tx.send(FetchEvent::Progress(FetcherType::Brew, "Starting Homebrew upgrade...".to_string())).await;

    let brew_path = find_brew_path();
    let script = format!("{brew_path} update && {brew_path} upgrade");

    let res = execute_and_stream_in_brush(&script, None, "Brew", verbose).await;
    match res {
        Ok(_) => {
            let _ = tx.send(FetchEvent::Finished(FetcherType::Brew, Vec::new())).await;
        }
        Err(e) => {
            let _ = tx.send(FetchEvent::Failed(FetcherType::Brew, format!("Homebrew upgrade failed: {e}"))).await;
        }
    }
}
