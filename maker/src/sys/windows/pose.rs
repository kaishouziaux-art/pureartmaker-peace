//! Poser le plugin et l'app dans Windows, et les retirer. L'installeur les porte dans ses ressources : un seul fichier, qui marche même ouvert depuis le zip.
use super::{FENETRE, dossier};
use crate::pose::Rate;
use std::fs::{self, File};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::Ordering::Relaxed;
use std::time::Duration;
use windows::Win32::Foundation::{CloseHandle, ERROR_CANCELLED, HWND};
use windows::Win32::Storage::FileSystem::{MOVEFILE_DELAY_UNTIL_REBOOT, MoveFileExW};
use windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, COINIT_DISABLE_OLE1DDE, CoCreateInstance, CoInitializeEx, IPersistFile};
use windows::Win32::System::LibraryLoader::{FindResourceW, LoadResource, LockResource, SizeofResource};
use windows::Win32::System::Registry::*;
use windows::Win32::System::Threading::{CreateMutexW, GetExitCodeProcess, INFINITE, OpenMutexW, SYNCHRONIZATION_SYNCHRONIZE, WaitForSingleObject};
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::SW_HIDE;
use windows::core::{GUID, HSTRING, Interface, PCWSTR, w};

const MENU: PCWSTR = w!(r"Software\Microsoft\Windows\CurrentVersion\Uninstall\PeaceSampleMaker");
const MENU_ESSAI: PCWSTR = w!(r"Software\PEACE Sample Maker essai");
/// Un nom que l'app tient tant qu'elle est ouverte.
const OUVERTE: PCWSTR = w!("PEACE Sample Maker est ouverte");
/// Ce que l'installeur porte, dans l'ordre où outils\windows.ps1 l'y range.
const PLUGIN: usize = 1;
const APP: usize = 2;
const RETIRE: usize = 3;

fn moi() -> PathBuf { std::env::current_exe().unwrap_or_default() }

/// Un des fichiers rangés dans ce programme. Aucun : il ne sait que retirer.
fn colis(k: usize) -> Option<&'static [u8]> {
    unsafe {
        // 10 : des octets bruts, RT_RCDATA
        let r = FindResourceW(None, PCWSTR(k as _), PCWSTR(10 as _));
        let (d, n) = (LockResource(LoadResource(None, r).ok()?), SizeofResource(None, r) as usize);
        (!d.is_null()).then(|| std::slice::from_raw_parts(d as *const u8, n))
    }
}
pub fn plein() -> bool { colis(PLUGIN).is_some() }

/// Où tout va. Dans un dossier d'essai, c'est le même rangement, à part.
struct Lieux { /** Dans le dossier VST3 que lisent tous les logiciels de musique. */ paquet: PathBuf, nous: PathBuf, menu: PathBuf }
fn lieux(essai: Option<&Path>) -> Lieux {
    let d = |nom: &str, id: &GUID| essai.map_or_else(|| dossier(id), |e| e.join(nom));
    Lieux {
        paquet: d("Common Files", &FOLDERID_ProgramFilesCommon).join("VST3").join("PEACE Sample Maker.vst3"),
        nous: d("Program Files", &FOLDERID_ProgramFiles).join("Pure Art Maker").join("PEACE Sample Maker"),
        menu: d("Programs", &FOLDERID_CommonPrograms).join("PEACE Sample Maker.lnk"),
    }
}
impl Lieux {
    fn dll(&self) -> PathBuf { self.paquet.join("Contents").join("x86_64-win").join("PEACE Sample Maker.vst3") }
    fn app(&self) -> PathBuf { self.nous.join("PeaceSampleMaker.exe") }
}
/// La ligne « Applications installées » de Windows.
fn registre(essai: Option<&Path>) -> (HKEY, PCWSTR) { if essai.is_some() { (HKEY_CURRENT_USER, MENU_ESSAI) } else { (HKEY_LOCAL_MACHINE, MENU) } }

/// L'app dit qu'elle est ouverte. Windows l'oublie tout seul quand elle se ferme.
pub fn annonce() { unsafe { let _ = CreateMutexW(None, false, OUVERTE); } }
/// Remplacée pendant qu'elle est ouverte, l'app jouerait encore l'ancienne version, et garderait le clavier MIDI pour elle.
pub fn ouverte() -> bool { unsafe { OpenMutexW(SYNCHRONIZATION_SYNCHRONIZE, false, OUVERTE).is_ok_and(|h| CloseHandle(h).is_ok()) } }

/// Ouvre l'app posée. Lancée par un administrateur, elle refuserait les fichiers qu'on y glisse : c'est alors le bureau qui l'ouvre.
pub fn ouvre(essai: Option<&Path>) {
    let app = lieux(essai).app();
    match std::env::var_os("SystemRoot").filter(|_| essai.is_none() && unsafe { IsUserAnAdmin() }.as_bool()) {
        Some(r) => super::ouvre(&PathBuf::from(r).join("explorer.exe"), Some(&app)),
        None => super::ouvre_fichier(&app),
    }
}

/// Déjà posés : ces versions-ci, d'autres, ou rien. Sans fichiers avec soi, on ne regarde que s'il y a quelque chose.
pub fn deja(essai: Option<&Path>) -> Option<bool> {
    let l = lieux(essai);
    let la = [(PLUGIN, l.dll()), (APP, l.app())].map(|(k, f)| (k, fs::read(f).ok()));
    la.iter().any(|x| x.1.is_some()).then(|| !plein() || la.iter().all(|(k, d)| d.as_deref() == colis(*k)))
}

/// Quelque chose de nous est encore là, même si un antivirus a pris les fichiers eux-mêmes : on doit pouvoir le retirer.
pub fn reste(essai: Option<&Path>) -> bool {
    let (l, (racine, menu), mut k) = (lieux(essai), registre(essai), HKEY::default());
    [&l.paquet, &l.nous, &l.menu].iter().any(|p| p.exists()) || unsafe { RegOpenKeyExW(racine, menu, None, KEY_READ, &mut k).is_ok() && RegCloseKey(k).is_ok() }
}

/// Le logiciel de musique dont on montre d'abord les étapes.
pub fn logiciel() -> usize {
    if [&FOLDERID_ProgramFiles, &FOLDERID_Documents].iter().any(|d| dossier(d).join("Image-Line").is_dir()) { 0 } else if dossier(&FOLDERID_ProgramData).join("Ableton").is_dir() { 1 } else { 2 }
}

/// Demande l'autorisation à Windows, dit quand elle est donnée, puis attend que le travail soit fait. Pour un essai, tout se passe ici, sans rien demander.
pub fn demande(essai: Option<&Path>, retire: bool, _fr: bool, accord: &dyn Fn()) -> Result<(), Rate> {
    if essai.is_some() { accord(); return fait(essai, retire); }
    // Windows garde le dossier d'où un programme est parti : lancé depuis le nôtre, on n'arriverait pas à l'effacer
    let _ = std::env::set_current_dir(std::env::temp_dir());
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
    let nom = format!("PeaceSampleMaker-{}-{}.old", std::process::id(), std::time::UNIX_EPOCH.elapsed().map_or(0, |d| d.as_nanos()));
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

/// Écrit à côté, relit, puis met à la place : une panne de courant ne laisse jamais un fichier à moitié écrit.
fn ecrit(p: &Path, d: &[u8]) -> Result<(), Rate> {
    if let Some(d) = p.parent() { fs::create_dir_all(d)?; }
    let (neuf, pret) = (p.with_extension("new"), p.with_extension("ready"));
    // un antivirus garde parfois un fichier neuf un instant, pour le regarder
    let insiste = |de: &Path, a: &Path| (0..20).any(|k| { if k > 0 { std::thread::sleep(Duration::from_millis(100)); } fs::rename(de, a).is_ok() });
    let r = (|| {
        let mut f = File::create(&neuf)?;
        f.write_all(d)?;
        f.sync_all()?;
        drop(f);
        if fs::read(&neuf)? != d { return Err(std::io::Error::other("relu autrement")); }
        // d'un coup, si personne ne tient l'ancien
        if fs::rename(&neuf, p).is_ok() { return Ok(()); }
        // sinon, l'ancien ne part que quand le neuf peut bouger : une mise à jour ratée laisse l'ancienne version
        if !insiste(&neuf, &pret) { return Err(std::io::Error::other("tenu")); }
        ecarte(p)?;
        if insiste(&pret, p) { Ok(()) } else { Err(std::io::Error::other("tenu")) }
    })();
    if r.is_err() { for f in [&neuf, &pret] { let _ = fs::remove_file(f); } }
    Ok(r?)
}

/// L'app dans le menu Démarrer.
fn raccourci(lien: &Path, app: &Path) -> windows::core::Result<()> {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE);
        let l: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)?;
        l.SetPath(&HSTRING::from(app.as_os_str()))?;
        if let Some(d) = lien.parent() { let _ = fs::create_dir_all(d); }
        l.cast::<IPersistFile>()?.Save(&HSTRING::from(lien.as_os_str()), true)
    }
}

/// Le travail lui-même, avec l'autorisation. `essai` : dans un dossier à part.
pub fn fait(essai: Option<&Path>, retire: bool) -> Result<(), Rate> {
    let (l, (racine, menu)) = (lieux(essai), registre(essai));
    let sortie = l.nous.join("Uninstall.exe");
    if retire {
        // les deux, même si l'un résiste ; de quoi réessayer reste là
        ecarte(&l.dll()).and(ecarte(&l.app()))?;
        if l.paquet.is_file() { ecarte(&l.paquet)?; }
        // le reste du paquet est à nous : rien d'autre n'y vit
        let _ = fs::remove_dir_all(&l.paquet);
        let _ = fs::remove_file(&l.menu);
        unsafe { let _ = RegDeleteTreeW(racine, menu); }
        let _ = ecarte(&sortie);
        // nos dossiers, seulement s'ils sont vides : un autre outil de la marque peut y habiter. Ceux qu'un logiciel occupe encore partent au prochain démarrage
        for d in l.dll().ancestors().skip(1).take(3).chain(l.app().ancestors().skip(1).take(2)) {
            if d.is_dir() && fs::remove_dir(d).is_err() { let _ = unsafe { MoveFileExW(&HSTRING::from(d.as_os_str()), None, MOVEFILE_DELAY_UNTIL_REBOOT) }; }
        }
        return Ok(());
    }
    // un fichier seul, posé là à la main, prendrait la place du dossier
    if l.paquet.is_file() { ecarte(&l.paquet)?; }
    // chacun pour soi : si un antivirus refuse l'un, l'autre est posé quand même
    let pose = |k: usize, f: &Path| -> Result<usize, Rate> { let d = colis(k).ok_or(Rate::Abime)?; ecrit(f, d)?; Ok(d.len()) };
    let (plugin, app) = (pose(PLUGIN, &l.dll()), pose(APP, &l.app()));
    // sans lui, l'app se trouve quand même : dans son dossier, et depuis la fin de l'installeur
    if app.is_ok() { let _ = raccourci(&l.menu, &l.app()); }
    let r = plugin.and(app).map(|_| ());
    if plugin.is_err() && app.is_err() {
        // rien n'est entré : ni dossier vide que les logiciels prendraient pour un plugin, ni ligne neuve dans les réglages de Windows
        for d in l.dll().ancestors().skip(1).take(3).chain(l.app().ancestors().skip(1).take(2)) { let _ = fs::remove_dir(d); }
        return r;
    }
    let retrait = pose(RETIRE, &sortie);
    // sans de quoi retirer, la ligne des réglages de Windows ne mènerait nulle part
    if retrait.is_err() { return r; }
    let poids: usize = [plugin, app, retrait].into_iter().flatten().sum();
    let s = |p: &Path| p.display().to_string();
    let mots = [
        ("DisplayName", "PEACE Sample Maker".into()), ("DisplayVersion", env!("CARGO_PKG_VERSION").into()), ("Publisher", "Pure Art Maker".into()), ("DisplayIcon", s(&l.app())),
        ("UninstallString", format!("\"{}\" --enlever", s(&sortie))), ("InstallLocation", s(&l.nous)), ("URLInfoAbout", "https://pureartmaker.com".to_string()),
    ];
    unsafe {
        let mut k = HKEY::default();
        if RegCreateKeyExW(racine, menu, None, None, REG_OPTION_NON_VOLATILE, KEY_WRITE, None, &mut k, None).is_ok() {
            for (n, v) in &mots { let v: Vec<u8> = v.encode_utf16().chain([0]).flat_map(u16::to_le_bytes).collect(); let _ = RegSetValueExW(k, &HSTRING::from(*n), None, REG_SZ, Some(&v)); }
            for (n, v) in [("EstimatedSize", (poids / 1024) as u32), ("NoModify", 1), ("NoRepair", 1)] { let _ = RegSetValueExW(k, &HSTRING::from(n), None, REG_DWORD, Some(&v.to_le_bytes())); }
            let _ = RegCloseKey(k);
        }
    }
    r
}

#[test]
fn pose_et_retire() {
    let d = std::env::temp_dir().join(format!("peace-maker-pose-{}", std::process::id()));
    let f = d.join("a").join("PEACE Sample Maker.vst3");
    ecrit(&f, b"premier").unwrap();
    // un logiciel tient encore l'ancien fichier, comme une DLL chargée : le nouveau passe quand même
    use std::os::windows::fs::OpenOptionsExt;
    let tenu = File::options().read(true).share_mode(1 | 4).open(&f).unwrap();
    ecrit(&f, b"deuxieme").unwrap();
    drop(tenu);
    assert_eq!(fs::read(&f).unwrap(), b"deuxieme");
    assert!(!f.with_extension("new").exists() && !f.with_extension("ready").exists());
    ecarte(&f).unwrap();
    ecarte(&f).unwrap();
    assert!(!f.exists());
    let lien = d.join("menu").join("Été.lnk");
    raccourci(&lien, &std::env::current_exe().unwrap()).unwrap();
    assert!(lien.is_file());
    fs::remove_dir_all(&d).unwrap();
}
