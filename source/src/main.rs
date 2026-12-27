//! Peace Melody, l'app.
#![windows_subsystem = "windows"]
use std::path::PathBuf;

fn main() {
    let a: Vec<_> = std::env::args_os().collect();
    if let Some(f) = a.iter().position(|x| x == "--scenario").and_then(|k| a.get(k + 1)) {
        // une app sans console : une erreur s'écrit à côté du scénario
        let journal = PathBuf::from(f).with_extension("erreur.txt");
        let _ = std::fs::remove_file(&journal);
        if let Err(e) = peace_melody::app::scenario::joue(f.as_ref()) { let _ = std::fs::write(journal, e); std::process::exit(1); }
        return;
    }
    peace_melody::sys::app(a.get(1).filter(|x| !x.to_string_lossy().starts_with('-')).map(PathBuf::from));
}
