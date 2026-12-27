//! Une fenêtre Windows, pour l'app comme pour le plugin. Son fil ne fait qu'écouter ; un autre dessine, sans jamais l'attendre.
use crate::vue::d3d11::D3d11;
use crate::vue::gpu::Gpu;
use crate::boucle::{Boucle, Entree, Hote, Raccourci, Toile, tourne};
use crate::vue::ui::Souris;
use std::cell::Cell;
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::mpsc::{Sender, channel};
use std::sync::Arc;
use std::time::Duration;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Dwm::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::LibraryLoader::{GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS, GET_MODULE_HANDLE_EX_FLAG_PIN, GET_MODULE_HANDLE_EX_FLAG_UNCHANGED_REFCOUNT, GetModuleHandleExW};
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::Shell::{DragAcceptFiles, DragFinish, DragQueryFileW, HDROP};
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{HSTRING, PCWSTR, Result, w};

/// Demande au fil de la fenêtre d'ouvrir la boîte de dialogue.
pub const OUVRE: u32 = WM_APP + 1;
/// Le plugin a quelque chose à dire à l'hôte, depuis le fil de la fenêtre.
pub const PARLE: u32 = WM_APP + 2;
/// La première image est prête : on peut montrer la fenêtre.
const PRETE: u32 = WM_APP + 3;
/// Le plugin prend le clavier le temps d'écrire un nom, ou le rend.
const CLAVIER: u32 = WM_APP + 4;

/// `ecrit` : un nom s'écrit dans le plugin. `avant` : la fenêtre à qui rendre le clavier ensuite.
pub struct Lien { tx: Sender<Entree>, main: Arc<AtomicBool>, app: bool, dedans: Cell<bool>, plein: Cell<Option<RECT>>, parle: Box<dyn Fn()>, ferme: AtomicBool, ecrit: Rc<Cell<bool>>, avant: Cell<HWND> }
impl Lien { fn dit(&self, e: Entree) { let _ = self.tx.send(e); } }

pub struct Fenetre { pub hwnd: HWND, lien: *mut Lien, fin: Arc<AtomicBool>, fil: Option<std::thread::JoinHandle<()>> }

/// La DLL ou l'exe qui contient ce code.
pub fn module() -> HINSTANCE {
    let mut h = HMODULE::default();
    unsafe { let _ = GetModuleHandleExW(GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS | GET_MODULE_HANDLE_EX_FLAG_UNCHANGED_REFCOUNT, PCWSTR(module as *const () as *const u16), &mut h); }
    h.into()
}

/// Le nom de la classe dépend de l'endroit où la DLL est chargée : deux versions du plugin ne se mélangent pas.
fn classe() -> HSTRING { HSTRING::from(format!("PeaceMelody{:x}", module().0 as usize)) }
/// La DLL s'en va : Windows ne doit plus appeler ce code.
pub fn oublie_classe() { unsafe { let _ = UnregisterClassW(&classe(), Some(module())); } }

impl Fenetre {
    /// Dans la fenêtre d'un hôte VST3.
    pub fn dans<H: Hote + Send + 'static>(parent: *mut std::ffi::c_void, l: i32, h: i32, hote: H, parle: Box<dyn Fn()>) -> Option<Fenetre> {
        // l'hôte peut lâcher le plugin pendant qu'une image se décode ou qu'un nom s'écrit : ce code reste en mémoire
        unsafe { let _ = GetModuleHandleExW(GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS | GET_MODULE_HANDLE_EX_FLAG_PIN, PCWSTR(module as *const () as *const u16), &mut HMODULE::default()); }
        Fenetre::ouvre(Some(HWND(parent)), l, h, hote, parle, |_| {}, |_| {}).ok()
    }

    /// `parent` : la fenêtre de l'hôte, sinon une vraie fenêtre. `parle` : appelé sur le fil de la fenêtre après un message PARLE.
    pub fn ouvre<H: Hote + Send + 'static>(parent: Option<HWND>, l: i32, h: i32, hote: H, parle: Box<dyn Fn()>, avant: impl FnOnce(&mut Boucle<H>) + Send + 'static, apres: impl FnOnce(Boucle<H>) + Send + 'static) -> Result<Fenetre> {
        unsafe {
            let classe = classe();
            // déjà connue après la première fois : Windows refuse sans mal
            RegisterClassW(&WNDCLASSW {
                style: CS_DBLCLKS | CS_HREDRAW | CS_VREDRAW, lpfnWndProc: Some(ecoute), hInstance: module(), hIcon: LoadIconW(Some(module()), PCWSTR(1 as _)).unwrap_or_default(),
                hbrBackground: HBRUSH(GetStockObject(BLACK_BRUSH).0), lpszClassName: PCWSTR(classe.as_ptr()), ..Default::default()
            });
            let (tx, rx) = channel();
            let (main, fin) = (Arc::new(AtomicBool::new(false)), Arc::new(AtomicBool::new(false)));
            let lien = Box::into_raw(Box::new(Lien { tx, main: main.clone(), app: parent.is_none(), dedans: false.into(), plein: None.into(), parle, ferme: false.into(), ecrit: Default::default(), avant: Default::default() }));
            let style = if parent.is_some() { WS_CHILD | WS_VISIBLE | WS_CLIPSIBLINGS } else { WS_OVERLAPPEDWINDOW };
            let (mut r, mut x, mut y) = (RECT { left: 0, top: 0, right: l, bottom: h }, 0, 0);
            if parent.is_none() {
                // la fenêtre tient toujours dans l'écran, au milieu
                let mut souris = POINT::default();
                let _ = GetCursorPos(&mut souris);
                let mut m = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
                let _ = GetMonitorInfoW(MonitorFromPoint(souris, MONITOR_DEFAULTTOPRIMARY), &mut m);
                let (el, eh) = (m.rcWork.right - m.rcWork.left, m.rcWork.bottom - m.rcWork.top);
                let _ = AdjustWindowRectEx(&mut r, style, false, WINDOW_EX_STYLE(0));
                let (bl, bh) = ((r.right - r.left) - l, (r.bottom - r.top) - h);
                // grande, mais avec le bureau visible autour
                let k = ((el as f32 * H::PART.0 - bl as f32) / l as f32).min((eh as f32 * H::PART.1 - bh as f32) / h as f32).max((900 - bl) as f32 / l as f32);
                let (l, h) = ((l as f32 * k) as i32 + bl, (h as f32 * k) as i32 + bh);
                (x, y) = (m.rcWork.left + (el - l) / 2, m.rcWork.top + (eh - h) / 2);
                r = RECT { left: 0, top: 0, right: l, bottom: h };
            }
            let hwnd = CreateWindowExW(WINDOW_EX_STYLE(0), &classe, w!("Peace Melody"), style, x, y, r.right - r.left, r.bottom - r.top, parent, None, Some(module()), Some(lien as _));
            let hwnd = match hwnd { Ok(h) => h, Err(e) => { drop(Box::from_raw(lien)); return Err(e); } };
            if parent.is_none() {
                DragAcceptFiles(hwnd, true);
                // la barre de titre prend la couleur du sous-bois (Windows 10 : sombre ; 11 : verte)
                for (quoi, v) in [(DWMWA_USE_IMMERSIVE_DARK_MODE, 1u32), (DWMWA_CAPTION_COLOR, 0x0A_120C), (DWMWA_BORDER_COLOR, 0x0A_120C)] { let _ = DwmSetWindowAttribute(hwnd, quoi, &v as *const u32 as _, 4); }
            }
            let mut c = RECT::default();
            let _ = GetClientRect(hwnd, &mut c);
            let (toile, f) = (Dessus(hwnd), fin.clone());
            let fil = std::thread::Builder::new().name("image".into()).spawn(move || {
                let toile = toile;
                let Some(gpu) = toile.carte() else {
                    MessageBoxW(None, w!("Peace Melody could not start the graphics card.\nUpdate your graphics driver, then try again."), w!("Peace Melody"), MB_ICONERROR);
                    toile.poste(WM_CLOSE, 0);
                    return;
                };
                let mut b = Boucle::nouvelle(gpu, hote, (c.right as u32, c.bottom as u32));
                avant(&mut b);
                apres(tourne(&toile, rx, b, &main, &f));
            }).ok();
            Ok(Fenetre { hwnd, lien, fin, fil })
        }
    }

    pub fn taille(&self, l: i32, h: i32) { unsafe { let _ = SetWindowPos(self.hwnd, None, 0, 0, l, h, SWP_NOZORDER | SWP_NOMOVE | SWP_NOACTIVATE); } }

    /// Écoute jusqu'à ce que la personne ferme la fenêtre.
    pub fn attend(&self) {
        unsafe {
            let mut m = MSG::default();
            while GetMessageW(&mut m, None, 0, 0).as_bool() { let _ = TranslateMessage(&m); DispatchMessageW(&m); if (*self.lien).ferme.load(Relaxed) { break; } }
        }
    }
}

impl Drop for Fenetre {
    fn drop(&mut self) {
        self.fin.store(true, Relaxed);
        unsafe { (*self.lien).ferme.store(true, Relaxed); }
        if let Some(f) = self.fil.take() {
            // le fil de l'image peut attendre celui-ci (redimensionnement) : on continue d'écouter en attendant
            unsafe { let mut m = MSG::default(); while !f.is_finished() { while PeekMessageW(&mut m, Some(self.hwnd), 0, 0, PM_REMOVE).as_bool() { DispatchMessageW(&m); } std::thread::sleep(Duration::from_millis(1)); } }
            let _ = f.join();
        }
        unsafe {
            clavier(self.hwnd, self.lien, false);
            SetWindowLongPtrW(self.hwnd, GWLP_USERDATA, 0);
            let _ = DestroyWindow(self.hwnd);
            drop(Box::from_raw(self.lien));
        }
    }
}

struct Dessus(HWND);
unsafe impl Send for Dessus {}
impl Dessus { fn poste(&self, m: u32, w: usize) { unsafe { let _ = PostMessageW(Some(self.0), m, WPARAM(w), LPARAM(0)); } } }
impl Toile for Dessus {
    fn carte(&self) -> Option<Box<dyn Gpu>> { D3d11::nouveau(Some(self.0)).ok().map(|g| Box::new(g) as _) }
    fn cachee(&self) -> bool { unsafe { IsIconic(self.0).as_bool() || !IsWindowVisible(self.0).as_bool() } }
    fn prete(&self) { self.poste(PRETE, 0); }
    fn parle(&self) { self.poste(PARLE, 0); }
    fn clavier(&self, oui: bool) { self.poste(CLAVIER, oui as usize); }
}

/// Le temps d'écrire un nom, le clavier est au plugin. Un logiciel de musique lit le clavier avant ses plugins : c'est donc nous qui lisons ses messages, comme le fait un menu ouvert. Ensuite, il retrouve le clavier là où il était.
unsafe fn clavier(hwnd: HWND, lien: *const Lien, oui: bool) {
    unsafe {
        let ecrit = (*lien).ecrit.clone();
        if !oui {
            if ecrit.replace(false) && GetFocus() == hwnd { let _ = SetFocus(Some((*lien).avant.get())); }
            return;
        }
        if (*lien).app || (*lien).ferme.load(Relaxed) || ecrit.replace(true) { return; }
        // l'hôte peut nous fermer pendant qu'on lit : `lien` n'existe alors plus
        let avant = SetFocus(Some(hwnd)).or_else(|_| GetParent(hwnd)).unwrap_or_default();
        if ecrit.get() { (*lien).avant.set(avant); }
        let mut m = MSG::default();
        while ecrit.get() {
            match GetMessageW(&mut m, None, 0, 0).0 {
                -1 => break,
                // l'hôte s'en va : son tour de lire ce message
                0 => { PostQuitMessage(m.wParam.0 as i32); break; }
                _ => { let _ = TranslateMessage(&m); DispatchMessageW(&m); }
            }
        }
    }
}

fn touche(l: LPARAM, w: WPARAM, bas: bool) -> Option<Entree> {
    let (code, repete) = ((l.0 >> 16) as u32 & 0x1FF, l.0 & 1 << 30 != 0);
    let (ctrl, maj) = unsafe { (GetKeyState(VK_CONTROL.0 as i32) < 0, GetKeyState(VK_SHIFT.0 as i32) < 0) };
    // un relâchement compte toujours, pour ne jamais laisser une note coincée
    if let Some(k) = super::PIANO.iter().position(|c| *c == code) && (!ctrl || !bas) { return (!repete || !bas).then_some(Entree::Piano(k as u8, bas)); }
    if !bas || (repete && w.0 != VK_LEFT.0 as usize && w.0 != VK_RIGHT.0 as usize) { return None; }
    let r = match (VIRTUAL_KEY(w.0 as u16), ctrl) {
        (VK_SPACE | VK_RETURN, _) => Raccourci::Espace,
        (VK_ESCAPE, _) => Raccourci::Echap,
        (VK_LEFT | VK_DOWN, _) => Raccourci::Octave(-1),
        (VK_RIGHT | VK_UP, _) => Raccourci::Octave(1),
        (VK_R, _) => Raccourci::Enregistre,
        (VK_O, true) => Raccourci::Ouvre,
        (VK_Z, true) => if maj { Raccourci::Refait } else { Raccourci::Annule },
        (VK_Y, true) => Raccourci::Refait,
        (VK_E | VK_S, true) => Raccourci::Exporte,
        (VIRTUAL_KEY(k @ (0x31..=0x38 | 0x70..=0x77)), _) => Raccourci::Lieu(((k - 1) & 15) as u8 & if k < 0x70 { 7 } else { 15 }),
        _ => return None,
    };
    Some(Entree::Raccourci(r))
}

unsafe extern "system" fn ecoute(hwnd: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    unsafe {
        if msg == WM_NCCREATE { SetWindowLongPtrW(hwnd, GWLP_USERDATA, (*(l.0 as *const CREATESTRUCTW)).lpCreateParams as isize); }
        let p = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *const Lien;
        if p.is_null() { return DefWindowProcW(hwnd, msg, w, l); }
        let lien = &*p;
        let (x, y) = (l.0 as i16 as f32, (l.0 >> 16) as i16 as f32);
        match msg {
            WM_ERASEBKGND => return LRESULT(1),
            WM_SIZE => { lien.dit(Entree::Taille((l.0 & 0xFFFF) as u32, (l.0 >> 16 & 0xFFFF) as u32)); return LRESULT(0); }
            WM_MOUSEMOVE => {
                if !lien.dedans.replace(true) { let _ = TrackMouseEvent(&mut TRACKMOUSEEVENT { cbSize: size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE, hwndTrack: hwnd, dwHoverTime: 0 }); }
                lien.dit(Entree::Souris(x, y, Souris::Bouge));
                return LRESULT(0);
            }
            // WM_MOUSELEAVE
            0x2A3 => { lien.dedans.set(false); lien.dit(Entree::Souris(-1.0, -1.0, Souris::Sort)); return LRESULT(0); }
            WM_LBUTTONDOWN | WM_LBUTTONDBLCLK => { SetCapture(hwnd); if lien.app { let _ = SetFocus(Some(hwnd)); } lien.dit(Entree::Souris(x, y, Souris::Appuie { double: msg == WM_LBUTTONDBLCLK })); return LRESULT(0); }
            WM_LBUTTONUP => { let _ = ReleaseCapture(); lien.dit(Entree::Souris(x, y, Souris::Lache)); return LRESULT(0); }
            // une autre fenêtre nous prend la souris bouton enfoncé : on n'entendra jamais qu'il se relève
            WM_CAPTURECHANGED if l.0 != hwnd.0 as isize => { lien.dit(Entree::Souris(-1.0, -1.0, Souris::Lache)); lien.dit(Entree::Souris(-1.0, -1.0, Souris::Sort)); return LRESULT(0); }
            WM_RBUTTONDOWN => { lien.dit(Entree::Souris(x, y, Souris::Droit)); return LRESULT(0); }
            WM_MOUSEWHEEL => { let mut q = POINT { x: x as i32, y: y as i32 }; let _ = ScreenToClient(hwnd, &mut q); lien.dit(Entree::Souris(q.x as f32, q.y as f32, Souris::Molette((w.0 >> 16) as i16 as f32 / 120.0))); return LRESULT(0); }
            WM_SETCURSOR if l.0 as u16 as u32 == HTCLIENT => { SetCursor(LoadCursorW(None, if lien.main.load(Relaxed) { IDC_HAND } else { IDC_ARROW }).ok()); return LRESULT(1); }
            WM_KEYDOWN | WM_SYSKEYDOWN if lien.app => {
                if w.0 == VK_F11.0 as usize || (msg == WM_SYSKEYDOWN && w.0 == VK_RETURN.0 as usize) { plein_ecran(hwnd, lien); return LRESULT(0); }
                if msg == WM_KEYDOWN { if let Some(e) = touche(l, w, true) { lien.dit(e); } return LRESULT(0); }
            }
            WM_KEYUP if lien.app => { if let Some(e) = touche(l, w, false) { lien.dit(e); } return LRESULT(0); }
            WM_KEYDOWN | WM_KEYUP if lien.ecrit.get() => return LRESULT(0),
            WM_CHAR if lien.app || lien.ecrit.get() => { if let Some(c) = char::from_u32(w.0 as u32) { lien.dit(Entree::Lettre(c)); } return LRESULT(0); }
            CLAVIER => { clavier(hwnd, p, w.0 == 1); return LRESULT(0); }
            WM_KILLFOCUS => lien.dit(Entree::Perdu),
            WM_DROPFILES => {
                let h = HDROP(w.0 as _);
                let mut t = vec![0u16; DragQueryFileW(h, 0, None) as usize + 1];
                let n = DragQueryFileW(h, 0, Some(&mut t)) as usize;
                DragFinish(h);
                lien.dit(Entree::Fichier(String::from_utf16_lossy(&t[..n]).into()));
                return LRESULT(0);
            }
            WM_GETMINMAXINFO if lien.app => { let m = &mut *(l.0 as *mut MINMAXINFO); m.ptMinTrackSize = POINT { x: 900, y: 540 }; return LRESULT(0); }
            WM_DPICHANGED if lien.app => { let r = &*(l.0 as *const RECT); let _ = SetWindowPos(hwnd, None, r.left, r.top, r.right - r.left, r.bottom - r.top, SWP_NOZORDER | SWP_NOACTIVATE); return LRESULT(0); }
            WM_CLOSE if lien.app => { lien.ferme.store(true, Relaxed); PostQuitMessage(0); return LRESULT(0); }
            OUVRE => { if let Some(e) = super::boite(hwnd, w.0 == 1, l.0 == 1) { lien.dit(e); } return LRESULT(0); }
            PARLE => { (lien.parle)(); return LRESULT(0); }
            PRETE => { if lien.app { let _ = ShowWindow(hwnd, SW_SHOWNORMAL); let _ = SetForegroundWindow(hwnd); } return LRESULT(0); }
            _ => {}
        }
        DefWindowProcW(hwnd, msg, w, l)
    }
}

unsafe fn plein_ecran(hwnd: HWND, lien: &Lien) {
    unsafe {
        match lien.plein.take() {
            Some(r) => { SetWindowLongPtrW(hwnd, GWL_STYLE, (WS_OVERLAPPEDWINDOW | WS_VISIBLE).0 as isize); let _ = SetWindowPos(hwnd, None, r.left, r.top, r.right - r.left, r.bottom - r.top, SWP_NOZORDER | SWP_FRAMECHANGED); }
            None => {
                let mut r = RECT::default();
                let _ = GetWindowRect(hwnd, &mut r);
                lien.plein.set(Some(r));
                let mut m = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
                let _ = GetMonitorInfoW(MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST), &mut m);
                let e = m.rcMonitor;
                SetWindowLongPtrW(hwnd, GWL_STYLE, (WS_POPUP | WS_VISIBLE).0 as isize);
                let _ = SetWindowPos(hwnd, None, e.left, e.top, e.right - e.left, e.bottom - e.top, SWP_NOZORDER | SWP_FRAMECHANGED);
            }
        }
    }
}
