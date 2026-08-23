#![forbid(unsafe_code)]

mod cli;
mod error;
mod fetchers;
mod shell;
mod ui;

use clap::Parser;
use miette::Result;
use std::time::Duration;
use tokio::sync::mpsc;
use tokio::time::timeout;

use cli::Args;
use fetchers::{
    apt::run_apt_fetcher,
    brew::run_brew_fetcher,
    flatpak::run_flatpak_fetcher,
    FetchEvent,
};

use ui::TerminalUi;

#[tokio::main]
async fn main() -> Result<()> {
    let args = Args::parse();

    if !args.json {
        println!("{}", ui::theme::BANNER);
    }

    // Determine the privilege mode
    let mut privilege_mode = shell::PrivilegeMode::None;
    if !args.no_sudo {
        // 1. Check if we are already root (UID 0)
        let is_root = tokio::process::Command::new("id")
            .arg("-u")
            .output()
            .await
            .map(|o| String::from_utf8_lossy(&o.stdout).trim() == "0")
            .unwrap_or(false);

        if is_root {
            privilege_mode = shell::PrivilegeMode::DirectRoot;
        } else {
            // 2. Try passwordless sudo
            let passwordless_sudo = tokio::process::Command::new("sudo")
                .arg("-n")
                .arg("true")
                .status()
                .await
                .map(|s| s.success())
                .unwrap_or(false);

            if passwordless_sudo {
                privilege_mode = shell::PrivilegeMode::PasswordlessSudo;
            } else {
                // 3. Prompt for sudo password
                if args.json {
                    eprintln!("🔑 [frusher] sudo credentials required for APT refresh.");
                }
                match shell::credentials::get_sudo_password() {
                    Ok(pwd) => privilege_mode = shell::PrivilegeMode::PasswordSudo(pwd),
                    Err(e) => {
                        if !args.json {
                            eprintln!("⚠️  Could not read sudo password: {e}. Running APT check without cache update.");
                        }
                    }
                }
            }
        }
    }

    // Create communication channels
    let (tx, mut rx) = mpsc::channel(100);

    // Spawn APT and Flatpak tasks based on mode (check or upgrade)
    let apt_tx = tx.clone();
    let privilege = privilege_mode.clone();
    let is_upgrade = args.upgrade;
    let is_verbose = args.verbose;

    let mut handles = Vec::new();

    if is_upgrade {
        handles.push(tokio::spawn(async move {
            fetchers::upgrade::run_apt_upgrade(privilege, is_verbose, apt_tx).await;
        }));

        let flatpak_tx = tx.clone();
        handles.push(tokio::spawn(async move {
            fetchers::upgrade::run_flatpak_upgrade(is_verbose, flatpak_tx).await;
        }));

        let brew_tx = tx.clone();
        handles.push(tokio::spawn(async move {
            fetchers::upgrade::run_brew_upgrade(is_verbose, brew_tx).await;
        }));
    } else {
        handles.push(tokio::spawn(async move {
            run_apt_fetcher(privilege, apt_tx).await;
        }));

        let flatpak_tx = tx.clone();
        handles.push(tokio::spawn(async move {
            run_flatpak_fetcher(flatpak_tx).await;
        }));

        let brew_tx = tx.clone();
        handles.push(tokio::spawn(async move {
            run_brew_fetcher(brew_tx).await;
        }));
    }


    // Drop main's sender so receiver closes when workers finish
    drop(tx);

    // In verbose mode, spinners are disabled to avoid messing up streamed stdout/stderr
    let ui = if args.json || (is_upgrade && is_verbose) {
        None
    } else {
        let mut terminal_ui = TerminalUi::new();
        if is_upgrade {
            terminal_ui.set_upgrade_mode();
        }
        Some(terminal_ui)
    };
    let mut all_updates = Vec::new();
    let mut errors = Vec::new();

    // Process events from the channel with global timeout guard
    let event_loop = async {
        while let Some(event) = rx.recv().await {
            if let Some(ref ui_renderer) = ui {
                ui_renderer.handle_event(event.clone());
            }
            match event {
                FetchEvent::UpdateFound(update) => {
                    all_updates.push(update);
                }
                FetchEvent::Finished(_, _updates) => {
                    // Handled by progress bars
                }
                FetchEvent::Failed(source, err) => {
                    errors.push(format!("{source:?}: {err}"));
                }
                _ => {}
            }
        }
    };

    let timeout_duration = Duration::from_secs(args.timeout);
    if let Err(_) = timeout(timeout_duration, event_loop).await {
        errors.push(format!("Operation timed out after {} seconds. Aborting in-flight tasks.", args.timeout));
        for handle in &handles {
            handle.abort();
        }
    }

    if is_upgrade {
        if errors.is_empty() {
            if !args.json {
                println!("\n✨ All upgrades completed successfully!");
            }
        } else {
            eprintln!("\n⚠️  Some upgrade operations failed:");
            for err in &errors {
                eprintln!("  - {err}");
            }
        }
    } else if args.json {
        let json_output = serde_json::to_string_pretty(&all_updates)
            .unwrap_or_else(|_| "[]".to_string());
        println!("{json_output}");
    } else {
        TerminalUi::render_results(&all_updates, &errors);
    }


    Ok(())
}
