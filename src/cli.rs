use clap::Parser;

#[derive(Parser, Debug)]
#[command(author, version, about = "Fast Rust Update Shell Helper (frusher) 🚀")]
pub struct Args {
    /// Output results in JSON format
    #[arg(short, long)]
    pub json: bool,

    /// Timeout for fetch tasks in seconds (default: 30)
    #[arg(short, long, default_value = "30")]
    pub timeout: u64,

    /// Run apt update check without sudo (will not refresh repositories)
    #[arg(long)]
    pub no_sudo: bool,

    /// Apply upgrades for APT and Flatpak packages
    #[arg(short, long)]
    pub upgrade: bool,

    /// Show real-time execution stdout/stderr from shell processes
    #[arg(short, long)]
    pub verbose: bool,
}
