pub mod apt;
pub mod brew;
pub mod flatpak;
pub mod upgrade;

use serde::{Serialize, Deserialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PackageUpdate {
    pub source: String,
    pub name: String,
    pub current_version: String,
    pub target_version: String,
    pub update_type: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FetcherType {
    Apt,
    Flatpak,
    Brew,
}

#[derive(Debug, Clone)]
pub enum FetchEvent {
    Progress(FetcherType, String),
    UpdateFound(PackageUpdate),
    Finished(FetcherType, Vec<PackageUpdate>),
    Failed(FetcherType, String),
}
