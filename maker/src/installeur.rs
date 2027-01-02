//! PEACE Sample Maker, l'installeur.
#![windows_subsystem = "windows"]

#[cfg(any(windows, target_os = "macos"))]
fn main() { peace_maker::pose::lance(); }
#[cfg(not(any(windows, target_os = "macos")))]
fn main() {}
