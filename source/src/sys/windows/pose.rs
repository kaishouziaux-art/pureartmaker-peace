//! Poser le plugin dans Windows, et le retirer. L'installeur porte le plugin collé à sa fin : un seul fichier, qui marche même ouvert depuis le zip.
use super::{FENETRE, dossier};
use crate::pose::Rate;
use std::fs::{self, File};
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::Ordering::Relaxed;
use windows::Win32::Foundation::{CloseHandle, ERROR_CANCELLED, HWND};
use windows::Win32::Storage::FileSystem::{MOVEFILE_DELAY_UNTIL_REBOOT, MoveFileExW};
use windows::Win32::System::Com::{COINIT_APARTMENTTHREADED, COINIT_DISABLE_OLE1DDE, CoInitializeEx};
use windows::Win32::System::Registry::*;
use windows::Win32::System::Threading::{GetExitCodeProcess, INFINITE, WaitForSingleObject};
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::SW_HIDE;
use windows::core::{HSTRING, PCWSTR, w};

/// Derrière le programme : le plugin, sa longueur, sa somme, puis ce mot.
/// shortcut: une signature payante se met après et cacherait ce mot, à chercher plus haut le jour où il y en a une
const MOT: &[u8; 8] = b"PEACEPAR";
const MENU: PCWSTR = w!(r"Software\Microsoft\Windows\CurrentVersion\Uninstall\PeaceMelody");
const MENU_ESSAI: PCWSTR = w!(r"Software\Peace Melody essai");

fn moi() -> PathBuf { std::env::current_exe().unwrap_or_default() }

/// Où commence le plugin dans ce fichier, sa longueur et sa somme.
fn place(f: &mut File) -> Option<(u64, u64, u64)> {
    let fin = f.seek(SeekFrom::End(-24)).ok()?;
    let mut b = [0u8; 24];
    f.read_exact(&mut b).ok()?;
    let n = |k: usize| u64::from_le_bytes(b[k..k + 8].try_into().unwrap());
    (b[16..] == MOT[..]).then_some((fin.checked_sub(n(0))?, n(0), n(8)))
}
/// FNV-1a : assez pour voir un téléchargement abîmé.
fn somme(d: &[u8]) -> u64 { d.iter().fold(0xcbf2_9ce4_8422_2325, |h, b| (h ^ *b as u64).wrapping_mul(0x100_0000_01b3)) }

/// Pour la fabrique : ce programme, avec le plugin collé derrière.
pub fn emballe(plugin: &Path, sortie: &Path) -> std::io::Result<()> {
    let (mut o, d) = (fs::read(moi())?, fs::read(plugin)?);
    let (long, somme) = (d.len() as u64, somme(&d));
    o.extend(d);
    o.extend(long.to_le_bytes());
    o.extend(somme.to_le_bytes());
    o.extend(MOT);
    fs::write(sortie, o)
}

pub fn plein() -> bool { File::open(moi()).ok().and_then(|mut f| place(&mut f)).is_some() }
fn colis() -> Result<Vec<u8>, Rate> {
    let mut f = File::open(moi())?;
    let (debut, long, attendue) = place(&mut f).ok_or(Rate::Abime)?;
    f.seek(SeekFrom::Start(debut))?;
    let mut d = Vec::new();
    f.take(long).read_to_end(&mut d)?;
    if somme(&d) == attendue && d.starts_with(b"MZ") { Ok(d) } else { Err(Rate::Abime) }
}

/// Les deux dossiers : celui des plugins VST3 de tous les logiciels, et le nôtre, pour « Applications installées ».
fn lieux(essai: Option<&Path>) -> (PathBuf, PathBuf) {
    let (commun, programmes) = match essai { Some(e) => (e.join("Common Files"), e.join("Program Files")), None => (dossier(&FOLDERID_ProgramFilesCommon), dossier(&FOLDERID_ProgramFiles)) };
    (commun.join("VST3").join("Peace Melody.vst3"), programmes.join("Pure Art Maker").join("Peace Melody"))
}
fn dll(paquet: &Path) -> PathBuf { paquet.join("Contents").join("x86_64-win").join("Peace Melody.vst3") }

/// Déjà posé : cette version-ci, une autre, ou rien. Sans le plugin avec soi, on ne regarde que s'il est là.
pub fn deja(essai: Option<&Path>) -> Option<bool> {
    let d = fs::read(dll(&lieux(essai).0)).ok()?;
    Some(if plein() { colis().is_ok_and(|c| c == d) } else { true })
}

/// Le logiciel de musique dont on montre d'abord les étapes.
pub fn logiciel() -> usize {
    if [&FOLDERID_ProgramFiles, &FOLDERID_Documents].iter().any(|d| dossier(d).join("Image-Line").is_dir()) { 0 } else if dossier(&FOLDERID_ProgramData).join("Ableton").is_dir() { 1 } else { 2 }
}

/// Demande l'autorisation à Windows, dit quand elle est donnée, puis attend que le travail soit fait. Pour un essai, tout se passe ici, sans rien demander.
pub fn demande(essai: Option<&Path>, retire: bool, _fr: bool, accord: &dyn Fn()) -> Result<(), Rate> {
    // un fichier abîmé se dit avant de demander quoi que ce soit
    if !retire { colis()?; }
    if essai.is_some() { accord(); return fait(essai, retire); }
    unsafe { let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE); }
    let (exe, args) = (HSTRING::from(moi().as_os_str()), if retire { w!("--retire") } else { w!("--pose") });
    let mut i = SHELLEXECUTEINFOW {
        cbSize: size_of::<SHELLEXECUTEINFOW>() as u32, fMask: SEE_MASK_NOCLOSEPROCESS | SEE_MASK_NOASYNC | SEE_MASK_FLAG_NO_UI, hwnd: HWND(FENETRE.load(Relaxed) as _),
        lpVerb: w!("runas"), lpFile: PCWSTR(exe.as_ptr()), lpParameters: args, nShow: SW_HIDE.0, ..Default::default()
    };
    unsafe {
        if let Err(e) = ShellExecuteExW(&mut i) { return Err(if e.code() == ERROR_CANCELLED.to_hresult() { Rate::Refus } else { Rate::Autre }); }
        accord();
        let mut code = 1;
        WaitForSingleObject(i.hProcess, INFINITE);
        let _ = GetExitCodeProcess(i.hProcess, &mut code);
        let _ = CloseHandle(i.hProcess);
        match code as i32 { 0 => Ok(()), c if c == 10 + Rate::Place as i32 => Err(Rate::Place), c if c == 10 + Rate::Abime as i32 => Err(Rate::Abime), _ => Err(Rate::Autre) }
    }
}

/// Fait de la place : supprime, ou met de côté un fichier qu'un logiciel tient encore. Windows l'efface alors au prochain démarrage.
fn ecarte(p: &Path) -> std::io::Result<()> {
    if fs::symlink_metadata(p).is_err() || fs::remove_file(p).is_ok() { return Ok(()); }
    let nom = format!("PeaceMelody-{}-{}.old", std::process::id(), std::time::UNIX_EPOCH.elapsed().map_or(0, |d| d.as_nanos()));
    let ailleurs = [std::env::var_os("SystemRoot").map(|r| PathBuf::from(r).join("Temp").join(&nom)), Some(p.with_file_name(&nom))];
    for a in ailleurs.into_iter().flatten() {
        if fs::rename(p, &a).is_ok() {
            // sans autorisation (un essai), Windows ne promet pas de l'effacer : il revient à côté du neuf, et partira avec lui
            if unsafe { MoveFileExW(&HSTRING::from(a.as_os_str()), None, MOVEFILE_DELAY_UNTIL_REBOOT) }.is_err() { let _ = fs::rename(&a, p.with_file_name(&nom)); }
            return Ok(());
        }
    }
    Err(std::io::Error::other("tenu"))
}

/// Écrit à côté, relit, puis met à la place : une panne de courant ne laisse jamais un plugin à moitié écrit.
fn ecrit(p: &Path, d: &[u8]) -> Result<(), Rate> {
    if let Some(d) = p.parent() { fs::create_dir_all(d)?; }
    let neuf = p.with_extension("new");
    let r = (|| {
        let mut f = File::create(&neuf)?;
        f.write_all(d)?;
        f.sync_all()?;
        drop(f);
        if fs::read(&neuf)? != d { return Err(std::io::Error::other("relu autrement")); }
        ecarte(p)?;
        fs::rename(&neuf, p)
    })();
    if r.is_err() { let _ = fs::remove_file(&neuf); }
    Ok(r?)
}

/// Le travail lui-même, avec l'autorisation. `essai` : dans un dossier à part.
pub fn fait(essai: Option<&Path>, retire: bool) -> Result<(), Rate> {
    let (paquet, nous) = lieux(essai);
    let (racine, menu) = if essai.is_some() { (HKEY_CURRENT_USER, MENU_ESSAI) } else { (HKEY_LOCAL_MACHINE, MENU) };
    let sortie = nous.join("Uninstall.exe");
    if retire {
        ecarte(&dll(&paquet))?;
        if paquet.is_file() { ecarte(&paquet)?; }
        // le reste du paquet est à nous : rien d'autre n'y vit
        let _ = fs::remove_dir_all(&paquet);
        unsafe { let _ = RegDeleteTreeW(racine, menu); }
        let _ = ecarte(&sortie);
        // seulement s'ils sont vides : un autre outil de la marque peut y habiter
        let _ = fs::remove_dir(&nous);
        if let Some(p) = nous.parent() { let _ = fs::remove_dir(p); }
        return Ok(());
    }
    let d = colis()?;
    // un fichier seul, posé là à la main, prendrait la place du dossier
    if paquet.is_file() { ecarte(&paquet)?; }
    ecrit(&dll(&paquet), &d)?;

    // pour retirer : le même programme, sans le plugin
    let mut f = File::open(moi())?;
    let (debut, ..) = place(&mut f).ok_or(Rate::Abime)?;
    let mut programme = Vec::new();
    f.rewind()?;
    f.take(debut).read_to_end(&mut programme)?;
    ecrit(&sortie, &programme)?;
    let s = |p: &Path| p.display().to_string();
    let mots = [
        ("DisplayName", "Peace Melody".into()), ("DisplayVersion", env!("CARGO_PKG_VERSION").into()), ("Publisher", "Pure Art Maker".into()), ("DisplayIcon", s(&sortie)),
        ("UninstallString", format!("\"{}\" --enlever", s(&sortie))), ("InstallLocation", s(&nous)), ("URLInfoAbout", "https://pureartmaker.com".to_string()),
    ];
    unsafe {
        let mut k = HKEY::default();
        if RegCreateKeyExW(racine, menu, None, None, REG_OPTION_NON_VOLATILE, KEY_WRITE, None, &mut k, None).is_ok() {
            for (n, v) in &mots { let v: Vec<u8> = v.encode_utf16().chain([0]).flat_map(u16::to_le_bytes).collect(); let _ = RegSetValueExW(k, &HSTRING::from(*n), None, REG_SZ, Some(&v)); }
            for (n, v) in [("EstimatedSize", ((d.len() + programme.len()) / 1024) as u32), ("NoModify", 1), ("NoRepair", 1)] { let _ = RegSetValueExW(k, &HSTRING::from(n), None, REG_DWORD, Some(&v.to_le_bytes())); }
            let _ = RegCloseKey(k);
        }
    }
    Ok(())
}

#[test]
fn pose_et_retire() {
    let d = std::env::temp_dir().join(format!("peace-pose-{}", std::process::id()));
    let f = d.join("a").join("Peace Melody.vst3");
    ecrit(&f, b"premier").unwrap();
    // un logiciel tient encore l'ancien fichier, comme une DLL chargée : le nouveau passe quand même
    use std::os::windows::fs::OpenOptionsExt;
    let tenu = File::options().read(true).share_mode(1 | 4).open(&f).unwrap();
    ecrit(&f, b"deuxieme").unwrap();
    drop(tenu);
    assert_eq!(fs::read(&f).unwrap(), b"deuxieme");
    assert!(!f.with_extension("new").exists());
    ecarte(&f).unwrap();
    ecarte(&f).unwrap();
    assert!(!f.exists());
    fs::remove_dir_all(&d).unwrap();
    assert_eq!(somme(b"foobar"), 0x8594_4171_f739_67e8);
}
