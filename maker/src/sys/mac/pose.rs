//! Poser le plugin et l'app sur le Mac, et les retirer. L'installeur est une app qui les porte dans ses ressources.
use crate::pose::Rate;
use objc2_app_kit::NSRunningApplication;
use objc2_foundation::ns_string;
use std::fs::{self, DirBuilder};
use std::io::Read;
use std::os::unix::fs::DirBuilderExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::Duration;

/// Le plugin et l'app : leur nom, leur dossier, et leur programme à l'intérieur.
const POSES: [[&str; 3]; 2] = [["PEACE Sample Maker.vst3", "Library/Audio/Plug-Ins/VST3", "PEACE Sample Maker"], ["PEACE Sample Maker.app", "Applications", "PeaceSampleMaker"]];

/// Un des deux, rangé dans cette app.
fn colis(k: usize) -> Option<PathBuf> { std::env::current_exe().ok()?.parent()?.parent().map(|p| p.join("Resources").join(POSES[k][0])).filter(|p| p.is_dir()) }
fn place(essai: Option<&Path>, k: usize) -> PathBuf { essai.unwrap_or(Path::new("/")).join(POSES[k][1]).join(POSES[k][0]) }
fn coeur(paquet: &Path, k: usize) -> Option<Vec<u8>> { fs::read(paquet.join("Contents/MacOS").join(POSES[k][2])).ok() }

/// Remplacée pendant qu'elle est ouverte, l'app jouerait encore l'ancienne version, et garderait le clavier MIDI pour elle.
pub fn ouverte() -> bool { NSRunningApplication::runningApplicationsWithBundleIdentifier(ns_string!("com.pureartmaker.peacesamplemaker")).count() > 0 }
/// Ouvre l'app posée.
pub fn ouvre(essai: Option<&Path>) { super::ouvre_fichier(&place(essai, 1)); }
/// Quelque chose de nous est encore là, même abîmé : on doit pouvoir le retirer.
pub fn reste(essai: Option<&Path>) -> bool { [0, 1].iter().any(|&k| fs::symlink_metadata(place(essai, k)).is_ok()) }

pub fn plein() -> bool { colis(0).is_some() }

/// Déjà posés : ces versions-ci, d'autres, ou rien. Sans fichiers avec soi, on ne regarde que s'il y a quelque chose.
pub fn deja(essai: Option<&Path>) -> Option<bool> {
    let la = [0, 1].map(|k| coeur(&place(essai, k), k));
    la.iter().any(Option::is_some).then(|| !plein() || [0, 1].iter().all(|&k| la[k].is_some() && la[k] == colis(k).and_then(|c| coeur(&c, k))))
}

/// Le logiciel de musique dont on montre d'abord les étapes.
pub fn logiciel() -> usize {
    let apps: Vec<String> = fs::read_dir("/Applications").into_iter().flatten().flatten().map(|a| a.file_name().to_string_lossy().into_owned()).collect();
    ["FL Studio", "Ableton Live"].iter().position(|n| apps.iter().any(|a| a.starts_with(n))).unwrap_or(2)
}

/// Une copie à part, que nous seuls pouvons écrire : avec l'autorisation, le Mac n'a pas toujours le droit de lire Téléchargements.
fn prepare(retire: bool) -> Result<PathBuf, Rate> {
    let t = PathBuf::from(format!("/private/tmp/peace-maker-{}-{}", std::process::id(), std::time::UNIX_EPOCH.elapsed().map_or(0, |d| d.as_nanos())));
    DirBuilder::new().mode(0o700).create(&t)?;
    let r = (0..if retire { 0 } else { 2 }).try_for_each(|k| {
        let o = Command::new("/usr/bin/ditto").arg(colis(k).ok_or(Rate::Abime)?).arg(t.join(POSES[k][0])).output()?;
        verdict(o.status.success(), &o.stderr)
    });
    if r.is_err() { let _ = fs::remove_dir_all(&t); }
    r.map(|_| t)
}

/// Ce que le Mac fait avec l'autorisation. Chaque nouveauté est copiée à côté, puis prend la place de l'ancienne, qui revient si ça rate : rien n'est jamais à moitié posé.
/// Le plugin et l'app, chacun pour soi : si le Mac refuse l'un, l'autre est posé quand même.
fn travail(t: &Path, essai: Option<&Path>, retire: bool) -> String {
    let q = |p: &Path| format!("'{}'", p.display().to_string().replace('\'', r"'\''"));
    let mut o = format!("touch {}; r=0", q(&t.join("accord")));
    for k in 0..2 {
        let a = place(essai, k);
        let (dossier, neuf, ancien) = (q(a.parent().unwrap_or(Path::new("/"))), q(&a.with_extension("new")), q(&t.join(format!("ancien {k}"))));
        let (a, copie) = (q(&a), q(&t.join(POSES[k][0])));
        o += &if retire { format!("; rm -rf {a} || r=1") } else {
            format!("; {{ mkdir -p {dossier} && rm -rf {neuf} && /usr/bin/ditto {copie} {neuf} && /usr/bin/xattr -cr {neuf} && chmod -R a+rX {neuf} && {{ [ \"$(id -u)\" != 0 ] || chown -R root:wheel {neuf}; }} \
                && {{ [ ! -e {a} -a ! -L {a} ] || mv {a} {ancien}; }} && {{ mv {neuf} {a} || {{ mv {ancien} {a}; false; }}; }} && touch {a}; }} || {{ rm -rf {neuf}; r=1; }}; rm -rf {ancien}")
        };
    }
    o + "; exit $r"
}

fn verdict(bien: bool, erreur: &[u8]) -> Result<(), Rate> {
    let e = String::from_utf8_lossy(erreur);
    if bien { Ok(()) } else if e.contains("(-128)") { Err(Rate::Refus) } else if e.contains("No space left") { Err(Rate::Place) } else { Err(Rate::Autre) }
}

/// Demande l'autorisation au Mac, dit quand elle est donnée, puis attend que le travail soit fait. Pour un essai, tout se passe ici, sans rien demander.
pub fn demande(essai: Option<&Path>, retire: bool, fr: bool, accord: &dyn Fn()) -> Result<(), Rate> {
    if essai.is_some() { accord(); return fait(essai, retire); }
    let t = prepare(retire)?;
    let mots = match (fr, retire) {
        (true, false) => "PEACE Sample Maker a besoin de ton accord pour s’installer.", (true, true) => "PEACE Sample Maker a besoin de ton accord pour être retiré.",
        (false, false) => "PEACE Sample Maker needs your permission to install.", (false, true) => "PEACE Sample Maker needs your permission to be removed.",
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
