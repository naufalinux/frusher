pub mod theme;

use indicatif::{MultiProgress, ProgressBar, ProgressStyle};
use comfy_table::{Table, Cell, Color, Attribute};
use crate::fetchers::{PackageUpdate, FetchEvent, FetcherType};

pub struct TerminalUi {
    _mp: MultiProgress,
    apt_pb: ProgressBar,
    flatpak_pb: ProgressBar,
    brew_pb: ProgressBar,
    is_upgrade: bool,
}


impl TerminalUi {
    pub fn new() -> Self {
        let mp = MultiProgress::new();
        let style = ProgressStyle::default_spinner()
            .template("{spinner:.green} {msg}")
            .unwrap();

        let apt_pb = mp.add(ProgressBar::new_spinner());
        apt_pb.set_style(style.clone());
        apt_pb.set_message("APT: Waiting...");

        let flatpak_pb = mp.add(ProgressBar::new_spinner());
        flatpak_pb.set_style(style.clone());
        flatpak_pb.set_message("Flatpak: Waiting...");

        let brew_pb = mp.add(ProgressBar::new_spinner());
        brew_pb.set_style(style);
        brew_pb.set_message("Brew: Waiting...");

        Self {
            _mp: mp,
            apt_pb,
            flatpak_pb,
            brew_pb,
            is_upgrade: false,
        }
    }

    pub fn set_upgrade_mode(&mut self) {
        self.is_upgrade = true;
        self.apt_pb.set_message("APT: Preparing upgrade...");
        self.flatpak_pb.set_message("Flatpak: Preparing upgrade...");
        self.brew_pb.set_message("Brew: Preparing upgrade...");
    }

    pub fn handle_event(&self, event: FetchEvent) {
        match event {
            FetchEvent::Progress(FetcherType::Apt, msg) => {
                self.apt_pb.set_message(format!("APT: {msg}"));
                self.apt_pb.tick();
            }
            FetchEvent::Progress(FetcherType::Flatpak, msg) => {
                self.flatpak_pb.set_message(format!("Flatpak: {msg}"));
                self.flatpak_pb.tick();
            }
            FetchEvent::Finished(FetcherType::Apt, updates) => {
                if self.is_upgrade {
                    self.apt_pb.finish_with_message("APT: Upgrade completed successfully");
                } else {
                    self.apt_pb.finish_with_message(format!("APT: Done ({} updates)", updates.len()));
                }
            }
            FetchEvent::Finished(FetcherType::Flatpak, updates) => {
                if self.is_upgrade {
                    self.flatpak_pb.finish_with_message("Flatpak: Upgrade completed successfully");
                } else {
                    self.flatpak_pb.finish_with_message(format!("Flatpak: Done ({} updates)", updates.len()));
                }
            }
            FetchEvent::Failed(FetcherType::Apt, err) => {
                self.apt_pb.abandon_with_message(format!("APT: Failed ({err})"));
            }
            FetchEvent::Failed(FetcherType::Flatpak, err) => {
                self.flatpak_pb.abandon_with_message(format!("Flatpak: Failed ({err})"));
            }
            FetchEvent::Progress(FetcherType::Brew, msg) => {
                self.brew_pb.set_message(format!("Brew: {msg}"));
                self.brew_pb.tick();
            }
            FetchEvent::Finished(FetcherType::Brew, updates) => {
                if self.is_upgrade {
                    self.brew_pb.finish_with_message("Brew: Upgrade completed successfully");
                } else {
                    self.brew_pb.finish_with_message(format!("Brew: Done ({} updates)", updates.len()));
                }
            }
            FetchEvent::Failed(FetcherType::Brew, err) => {
                self.brew_pb.abandon_with_message(format!("Brew: Failed ({err})"));
            }
            _ => {}
        }
    }


    pub fn render_results(updates: &[PackageUpdate], errors: &[String]) {
        if !errors.is_empty() {
            eprintln!("\n⚠️  Warnings/Errors occurred during fetching:");
            for err in errors {
                eprintln!("  - {err}");
            }
        }

        if updates.is_empty() {
            println!("\n✨ Your system is fully up to date!");
            return;
        }

        println!("\n🚀 {} updates available:\n", updates.len());

        let mut table = Table::new();
        table.set_header(vec![
            Cell::new("Source").add_attribute(Attribute::Bold),
            Cell::new("Package Name").add_attribute(Attribute::Bold),
            Cell::new("Current").add_attribute(Attribute::Bold),
            Cell::new("Target").add_attribute(Attribute::Bold),
            Cell::new("Type").add_attribute(Attribute::Bold),
        ]);

        for update in updates {
            let source_cell = Cell::new(&update.source);
            let source_cell = match update.source.as_str() {
                "APT" => source_cell.fg(Color::Blue),
                "Flatpak" => source_cell.fg(Color::DarkYellow),
                "Brew" => source_cell.fg(Color::Green),
                _ => source_cell,
            };

            let type_cell = Cell::new(&update.update_type);
            let type_cell = match update.update_type.as_str() {
                "Security" => type_cell.fg(Color::Red).add_attribute(Attribute::Bold),
                _ => type_cell.fg(Color::Green),
            };

            table.add_row(vec![
                source_cell,
                Cell::new(&update.name),
                Cell::new(&update.current_version),
                Cell::new(&update.target_version),
                type_cell,
            ]);
        }

        println!("{table}");
        println!("\n✨ Run 'sudo apt upgrade && flatpak update && brew upgrade' to apply updates.");
    }
}
