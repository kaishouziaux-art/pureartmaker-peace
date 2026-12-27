//! Poser le plugin sur le Mac, et le retirer. L'installeur est une app qui porte le plugin dans ses ressources.
use crate::pose::Rate;
use std::fs::{self, DirBuilder};
use std::io::Read;
use std::os::unix::fs::DirBuilderExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::Duration;

const NOM: &str = "Peace Melody.vst3";

/// Le plugin rangé dans cette app.
fn colis() -> Option<PathBuf> { std::env::current_exe().ok()?.parent()?.parent().map(|p| p.join("Resources").join(NOM)).filter(|p| p.is_dir()) }
fn place(essai: Option<&Path>) -> PathBuf { essai.unwrap_or(Path::new("/")).join("Library/Audio/Plug-Ins/VST3").join(NOM) }
fn coeur(paquet: &Path) -> Option<Vec<u8>> { fs::read(paquet.join("Contents/MacOS/Peace Melody")).ok() }

pub fn plein() -> bool { colis().is_some() }

/// Déjà posé : cette version-ci, une autre, ou rien. Sans le plugin avec soi, on ne regarde que s'il est là.
pub fn deja(essai: Option<&Path>) -> Option<bool> {
    let la = coeur(&place(essai))?;
    Some(colis().is_none_or(|c| coeur(&c).is_some_and(|c| c == la)))
}

/// Le logiciel de musique dont on montre d'abord les étapes.
pub fn logiciel() -> usize {
    let apps: Vec<String> = fs::read_dir("/Applications").into_iter().flatten().flatten().map(|a| a.file_name().to_string_lossy().into_owned()).collect();
    ["FL Studio", "Ableton Live"].iter().position(|n| apps.iter().any(|a| a.starts_with(n))).unwrap_or(2)
}

/// Une copie à part, que nous seuls pouvons écrire : avec l'autorisation, le Mac n'a pas toujours le droit de lire Téléchargements.
fn prepare(retire: bool) -> Result<PathBuf, Rate> {
    let t = PathBuf::from(format!("/private/tmp/peace-{}-{}", std::process::id(), std::time::UNIX_EPOCH.elapsed().map_or(0, |d| d.as_nanos())));
    DirBuilder::new().mode(0o700).create(&t)?;
    if !retire {
        let o = Command::new("/usr/bin/ditto").arg(colis().ok_or(Rate::Abime)?).arg(t.join(NOM)).output()?;
        if let Err(e) = verdict(o.status.success(), &o.stderr) { let _ = fs::remove_dir_all(&t); return Err(e); }
    }
    Ok(t)
}

/// Ce que le Mac fait avec l'autorisation. Le nouveau plugin est copié à côté, puis prend la place de l'ancien : rien n'est jamais à moitié posé.
fn travail(t: &Path, essai: Option<&Path>, retire: bool) -> String {
    let q = |p: &Path| format!("'{}'", p.display().to_string().replace('\'', r"'\''"));
    let a = place(essai);
    let (dossier, neuf) = (q(a.parent().unwrap_or(Path::new("/"))), q(&a.with_extension("new")));
    let (a, marque, copie) = (q(&a), q(&t.join("accord")), q(&t.join(NOM)));
    if retire { return format!("touch {marque}; rm -rf {a}"); }
    format!("touch {marque}; mkdir -p {dossier} && rm -rf {neuf} && /usr/bin/ditto {copie} {neuf} && /usr/bin/xattr -cr {neuf} && chmod -R a+rX {neuf} && {{ [ \"$(id -u)\" != 0 ] || chown -R root:wheel {neuf}; }} && rm -rf {a} && mv {neuf} {a} || {{ rm -rf {neuf}; exit 1; }}")
}

fn verdict(bien: bool, erreur: &[u8]) -> Result<(), Rate> {
    let e = String::from_utf8_lossy(erreur);
    if bien { Ok(()) } else if e.contains("-128") { Err(Rate::Refus) } else if e.contains("No space left") { Err(Rate::Place) } else { Err(Rate::Autre) }
}

/// Demande l'autorisation au Mac, dit quand elle est donnée, puis attend que le travail soit fait. Pour un essai, tout se passe ici, sans rien demander.
pub fn demande(essai: Option<&Path>, retire: bool, fr: bool, accord: &dyn Fn()) -> Result<(), Rate> {
    if essai.is_some() { accord(); return fait(essai, retire); }
    let t = prepare(retire)?;
    let mots = match (fr, retire) {
        (true, false) => "Peace Melody a besoin de ton accord pour s’installer.", (true, true) => "Peace Melody a besoin de ton accord pour être retiré.",
        (false, false) => "Peace Melody needs your permission to install.", (false, true) => "Peace Melody needs your permission to be removed.",
    };
    let r = (|| {
        let mut o = Command::new("/usr/bin/osascript").args(["-e", "on run a", "-e", "do shell script (item 1 of a) with prompt (item 2 of a) with administrator privileges without altering line endings", "-e", "end run"])
            .arg(travail(&t, None, retire)).arg(mots).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::piped()).spawn()?;
        let mut dit = false;
        let fini = loop {
            if !dit && t.join("accord").exists() { dit = true; accord(); }
            if let Some(s) = o.try_wait()? { break s; }
            std::thread::sleep(Duration::from_millis(40));
        };
        let mut e = Vec::new();
        if let Some(mut s) = o.stderr.take() { s.read_to_end(&mut e)?; }
        verdict(fini.success(), &e)
    })();
    let _ = fs::remove_dir_all(&t);
    r
}

/// Le travail lui-même, sans demander : dans un dossier d'essai, ou lancé par l'administrateur.
pub fn fait(essai: Option<&Path>, retire: bool) -> Result<(), Rate> {
    let t = prepare(retire)?;
    let o = Command::new("/bin/sh").arg("-c").arg(travail(&t, essai, retire)).output();
    let _ = fs::remove_dir_all(&t);
    let o = o?;
    verdict(o.status.success(), &o.stderr)
}
