//! PEACE Sample Maker, l'app.
#![windows_subsystem = "windows"]

#[cfg(any(windows, target_os = "macos"))]
fn main() {
    let a: Vec<_> = std::env::args_os().collect();
    if let Some(f) = a.iter().position(|x| x == "--scenario").and_then(|k| a.get(k + 1)) { return peace_maker::scenario::app(f.as_ref()); }
    peace_maker::sys::app(a.iter().skip(1).filter(|x| !x.to_string_lossy().starts_with('-')).map(Into::into).collect());
}
#[cfg(not(any(windows, target_os = "macos")))]
fn main() {}
