//! Peace Melody, l'app.
#![windows_subsystem = "windows"]
use std::path::PathBuf;

fn main() {
    let a: Vec<_> = std::env::args_os().collect();
    if let Some(f) = a.iter().position(|x| x == "--scenario").and_then(|k| a.get(k + 1)) { return peace_melody::app::scenario::app(f.as_ref()); }
    peace_melody::sys::app(a.get(1).filter(|x| !x.to_string_lossy().starts_with('-')).map(PathBuf::from));
}
