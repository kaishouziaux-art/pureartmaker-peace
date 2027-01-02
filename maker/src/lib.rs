//! PEACE Sample Maker : deux sons, un curseur, et un seul son au milieu.
#[cfg(any(windows, target_os = "macos"))]
pub mod app;
#[cfg(any(windows, target_os = "macos"))]
pub mod atelier;
#[cfg(any(windows, target_os = "macos"))]
pub mod boucle;
pub mod fichier;
pub mod midi;
pub mod params;
#[cfg(any(windows, target_os = "macos"))]
pub mod plugin;
#[cfg(any(windows, target_os = "macos"))]
pub mod pose;
#[cfg(any(windows, target_os = "macos"))]
pub mod scenario;
pub mod son;
pub mod sys;
pub mod vue;
