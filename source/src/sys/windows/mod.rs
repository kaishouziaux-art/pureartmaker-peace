//! Tout ce qui est propre à Windows. Le Mac a les mêmes fonctions, sous les mêmes noms.
mod bluetooth;
pub mod fenetre;
mod film;
mod midi;
pub mod pose;
pub(crate) mod son;
pub use fenetre::Fenetre;
pub use film::Film;
pub use midi::Midi;

use crate::app::App;
use crate::boucle::{Boucle, Entree, Hote};
use crate::vue::d3d11::D3d11;
use crate::vue::gpu::Gpu;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicIsize, AtomicU32, Ordering::{Relaxed, SeqCst}};
use windows::Win32::Foundation::*;
use windows::Win32::Globalization::{GetUserDefaultUILanguage, NormalizationC, NormalizeString};
use windows::Win32::System::Com::*;
use windows::Win32::UI::HiDpi::{DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, SetProcessDpiAwarenessContext};
use windows::Win32::UI::Input::KeyboardAndMouse::{MAPVK_VK_TO_CHAR, MAPVK_VSC_TO_VK_EX, MapVirtualKeyW};
use windows::Win32::UI::Shell::Common::COMDLG_FILTERSPEC;
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::{PostMessageW, SW_SHOWNORMAL, WM_CLOSE};
use windows::core::{GUID, HSTRING, PCWSTR, w};

/// Le genre de fenêtre qu'un hôte VST3 nous donne.
pub const GENRE_FENETRE: &std::ffi::CStr = c"HWND";

/// La fenêtre de l'app, pour lui demander une boîte de dialogue.
static FENETRE: AtomicIsize = AtomicIsize::new(0);

/// Place des touches de piano sur un clavier d'ordinateur, quel que soit son alphabet : do, do dièse, ré…
pub const PIANO: [u32; 17] = [0x1E, 0x11, 0x1F, 0x12, 0x20, 0x21, 0x14, 0x22, 0x15, 0x23, 0x16, 0x24, 0x25, 0x18, 0x26, 0x19, 0x27];

/// Ce qui est écrit sur ces touches.
pub fn lettres() -> Vec<char> {
    PIANO.iter().map(|c| unsafe { char::from_u32(MapVirtualKeyW(MapVirtualKeyW(*c, MAPVK_VSC_TO_VK_EX), MAPVK_VK_TO_CHAR) & 0xFFFF) }.filter(|c| !c.is_control()).unwrap_or(' ').to_ascii_uppercase()).collect()
}

pub fn francais() -> bool { unsafe { GetUserDefaultUILanguage() & 0x3FF == 0x0C } }

/// Un fichier venu d'un Mac a ses accents à part de leur lettre. Les recolle, sinon la police ne sait pas les écrire.
pub fn recolle(s: &str) -> String {
    let mut o = vec![0; s.len() * 3 + 1];
    let n = unsafe { NormalizeString(NormalizationC, &s.encode_utf16().collect::<Vec<_>>(), Some(&mut o)) };
    if n > 0 { String::from_utf16_lossy(&o[..n as usize]) } else { s.into() }
}

fn dossier(id: &GUID) -> PathBuf {
    unsafe {
        SHGetKnownFolderPath(id, KF_FLAG_DEFAULT, None).map(|p| { let s = p.to_string().unwrap_or_default(); CoTaskMemFree(Some(p.0 as _)); PathBuf::from(s) }).unwrap_or_else(|_| std::env::temp_dir())
    }
}
pub fn dossier_videos() -> PathBuf { dossier(&FOLDERID_Videos) }
pub fn dossier_reglages() -> PathBuf { dossier(&FOLDERID_RoamingAppData) }

/// Ce que Windows est en train d'ouvrir pour nous.
static OUVRE: AtomicU32 = AtomicU32::new(0);
/// Sans bloquer la fenêtre : Windows met parfois une seconde à ouvrir un programme tout neuf.
fn a_part(f: impl FnOnce() + Send + 'static) {
    OUVRE.fetch_add(1, SeqCst);
    std::thread::spawn(move || { unsafe { let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED); } f(); OUVRE.fetch_sub(1, SeqCst); });
}

pub fn montre_fichier(p: &Path) {
    let p = p.to_path_buf();
    a_part(move || unsafe {
        let l = ILCreateFromPathW(&HSTRING::from(p.as_os_str()));
        if !l.is_null() { let _ = SHOpenFolderAndSelectItems(l, None, 0); ILFree(Some(l)); }
    });
}

pub fn ouvre_fichier(p: &Path) { ouvre(p, None) }
/// `avec` : ce que le programme doit ouvrir à son tour.
fn ouvre(p: &Path, avec: Option<&Path>) {
    let (p, avec) = (HSTRING::from(p.as_os_str()), avec.map(|a| HSTRING::from(format!("\"{}\"", a.display()))));
    a_part(move || unsafe { ShellExecuteW(None, w!("open"), &p, avec.as_ref().map_or(PCWSTR::null(), |a| PCWSTR(a.as_ptr())), None, SW_SHOWNORMAL); });
}

pub fn choisit_midi(fr: bool) { choisit(fr, false); }
pub fn choisit_dossier(fr: bool) { choisit(fr, true); }
fn choisit(fr: bool, dossier: bool) {
    let f = FENETRE.load(Relaxed);
    if f != 0 { unsafe { let _ = PostMessageW(Some(HWND(f as _)), fenetre::OUVRE, WPARAM(fr as usize), LPARAM(dossier as isize)); } }
}

/// La boîte « Ouvrir » de Windows, sur le fil de la fenêtre : un fichier MIDI, ou un dossier.
fn boite(parent: HWND, fr: bool, dossier: bool) -> Option<Entree> {
    unsafe {
        let d: IFileOpenDialog = CoCreateInstance(&FileOpenDialog, None, CLSCTX_ALL).ok()?;
        let nom = if fr { w!("Fichiers MIDI") } else { w!("MIDI files") };
        if dossier { d.SetOptions(d.GetOptions().ok()? | FOS_PICKFOLDERS | FOS_FORCEFILESYSTEM).ok()?; } else { d.SetFileTypes(&[COMDLG_FILTERSPEC { pszName: nom, pszSpec: w!("*.mid;*.midi") }]).ok()?; }
        d.Show(Some(parent)).ok()?;
        let p = d.GetResult().ok()?.GetDisplayName(SIGDN_FILESYSPATH).ok()?;
        let s = p.to_string().ok();
        CoTaskMemFree(Some(p.0 as _));
        s.map(PathBuf::from).map(if dossier { Entree::Dossier } else { Entree::Fichier })
    }
}

/// Une carte graphique sans fenêtre, pour exporter.
pub fn carte() -> Result<Box<dyn Gpu>, String> { D3d11::nouveau(None).map(|g| Box::new(g) as Box<dyn Gpu>).map_err(|e| e.message()) }

/// `fichier` : un MIDI glissé sur l'icône.
pub fn app(fichier: Option<PathBuf>) {
    pose::annonce();
    seule(App::lance, |b| if let Some(f) = fichier { b.entree(Entree::Fichier(f)); }, |mut b| b.hote.range());
}

/// Une vraie fenêtre, jusqu'à ce que la personne la ferme.
pub fn seule<H: Hote + Send + 'static>(hote: impl FnOnce() -> H, avant: impl FnOnce(&mut Boucle<H>) + Send + 'static, apres: impl FnOnce(Boucle<H>) + Send + 'static) {
    unsafe {
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
    }
    let f = fenetre::Fenetre::ouvre(None, 1600, 900, hote(), Box::new(|| {}), avant, apres);
    if let Ok(f) = f { FENETRE.store(f.hwnd.0 as isize, Relaxed); f.attend(); FENETRE.store(0, Relaxed); }
    // quitter au milieu d'une ouverture laisserait un programme à moitié né, bloqué pour toujours
    for _ in 0..500 { if OUVRE.load(SeqCst) == 0 { break; } std::thread::sleep(std::time::Duration::from_millis(10)); }
}
/// Ferme la fenêtre, comme avec sa croix.
pub fn quitte() {
    let f = FENETRE.load(Relaxed);
    if f != 0 { unsafe { let _ = PostMessageW(Some(HWND(f as _)), WM_CLOSE, WPARAM(0), LPARAM(0)); } }
}
