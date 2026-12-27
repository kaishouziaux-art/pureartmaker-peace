//! Le son sur Windows : WASAPI partagé, au plus court que la carte accepte. Suit la sortie de l'ordinateur quand elle change.
use crate::son::Moteur;
use crate::sys::sortie::{Etat, RETARDS};
use std::sync::atomic::Ordering::Relaxed;
use windows::Win32::Devices::FunctionDiscovery::PKEY_Device_FriendlyName;
use windows::Win32::Foundation::{CloseHandle, HANDLE, WAIT_OBJECT_0};
use windows::Win32::Media::Audio::*;
use windows::Win32::System::Com::*;
use windows::Win32::System::Threading::{AvSetMmThreadCharacteristicsW, CreateEventW, WaitForSingleObject};
use windows::core::{HSTRING, Interface, Result, w};

pub struct Carte(Option<IMMDeviceEnumerator>);
impl Carte {
    pub fn nouvelle() -> Carte {
        unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
            let _ = AvSetMmThreadCharacteristicsW(w!("Pro Audio"), &mut 0);
            Carte(CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL).ok())
        }
    }
    /// Les sorties branchées : identifiant et nom.
    pub fn liste(&self) -> Option<Vec<(String, String)>> { unsafe { liste(self.0.as_ref()?) }.ok() }
    /// Joue jusqu'à ce que la sortie change ou disparaisse. Faux : rien ne marche.
    pub fn joue(&self, m: &mut Moteur, e: &Etat) -> bool { self.0.as_ref().is_some_and(|x| unsafe { joue(x, m, e) }.is_ok()) }
}
unsafe fn liste(enumere: &IMMDeviceEnumerator) -> Result<Vec<(String, String)>> {
    unsafe {
        let c = enumere.EnumAudioEndpoints(eRender, DEVICE_STATE_ACTIVE)?;
        let mut l = Vec::new();
        for i in 0..c.GetCount()? {
            let d = c.Item(i)?;
            let id = d.GetId()?;
            let nom = d.OpenPropertyStore(STGM_READ).and_then(|p| p.GetValue(&PKEY_Device_FriendlyName)).map(|v| v.to_string()).unwrap_or_default();
            l.push((id.to_string().unwrap_or_default(), nom));
            CoTaskMemFree(Some(id.0 as _));
        }
        Ok(l)
    }
}

struct Signal(HANDLE);
impl Drop for Signal { fn drop(&mut self) { unsafe { let _ = CloseHandle(self.0); } } }

unsafe fn joue(enumere: &IMMDeviceEnumerator, m: &mut Moteur, e: &Etat) -> Result<()> {
    unsafe {
        let id = e.choisie();
        let nom_du = |d: &IMMDevice| -> Result<String> { let p = d.GetId()?; let s = p.to_string().unwrap_or_default(); CoTaskMemFree(Some(p.0 as _)); Ok(s) };
        let sortie = match &id { Some(id) => enumere.GetDevice(&HSTRING::from(id))?, None => enumere.GetDefaultAudioEndpoint(eRender, eConsole)? };
        let ouverte = nom_du(&sortie)?;
        let signal = Signal(CreateEventW(None, false, false, None)?);

        let mut client: IAudioClient = sortie.Activate(CLSCTX_ALL, None)?;
        let format = client.GetMixFormat()?;
        let f = *format;
        let (sr, canaux) = (f.nSamplesPerSec, f.nChannels as usize);
        // en mode partagé, Windows mélange toujours en nombres à virgule ; sinon on lui demande de convertir
        let virgule = f.wBitsPerSample == 32 && (f.wFormatTag == 3 || (f.wFormatTag == 0xFFFE && (*(format as *const WAVEFORMATEXTENSIBLE)).SubFormat.data1 == 3));
        let mut pret = false;
        if virgule && let Ok(c) = client.cast::<IAudioClient3>() {
            let (mut _d, mut pas, mut min, mut max) = (0, 0, 0, 0);
            if c.GetSharedModeEnginePeriod(format, &mut _d, &mut pas, &mut min, &mut max).is_ok() && pas > 0 {
                // cinq millièmes de seconde : immédiat sous les doigts, sans demander trop aux petits portables
                let p = min.max((sr / 200).div_ceil(pas) * pas).min(max);
                pret = c.InitializeSharedAudioStream(AUDCLNT_STREAMFLAGS_EVENTCALLBACK, p, format, None).is_ok();
            }
        }
        let mut canaux = canaux;
        if !pret {
            client = sortie.Activate(CLSCTX_ALL, None)?;
            if virgule { client.Initialize(AUDCLNT_SHAREMODE_SHARED, AUDCLNT_STREAMFLAGS_EVENTCALLBACK, 0, 0, format, None)?; }
            else {
                canaux = 2;
                let g = WAVEFORMATEX { wFormatTag: 3, nChannels: 2, nSamplesPerSec: sr, nAvgBytesPerSec: sr * 8, nBlockAlign: 8, wBitsPerSample: 32, cbSize: 0 };
                client.Initialize(AUDCLNT_SHAREMODE_SHARED, AUDCLNT_STREAMFLAGS_EVENTCALLBACK | AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM | AUDCLNT_STREAMFLAGS_SRC_DEFAULT_QUALITY, 0, 0, &g, None)?;
            }
        }
        CoTaskMemFree(Some(format as _));
        client.SetEventHandle(signal.0)?;
        let taille = client.GetBufferSize()?;
        let rendu: IAudioRenderClient = client.GetService()?;
        m.frequence(sr as f32);
        let (mut g, mut d) = (vec![0.0f32; taille as usize], vec![0.0f32; taille as usize]);
        client.Start()?;
        let mut tours = 0u32;
        let r = loop {
            if e.lache() { break Ok(()); }
            if WaitForSingleObject(signal.0, 400) != WAIT_OBJECT_0 { break Ok(()); }
            let n = match client.GetCurrentPadding() { Ok(p) => (taille - p) as usize, Err(e) => break Err(e) };
            if n == taille as usize && tours > 2 { RETARDS.fetch_add(1, Relaxed); }
            if n > 0 {
                let p = match rendu.GetBuffer(n as u32) { Ok(p) => p as *mut f32, Err(e) => break Err(e) };
                m.rend(&mut g[..n], &mut d[..n], &[], None);
                let o = std::slice::from_raw_parts_mut(p, n * canaux);
                for (i, c) in o.chunks_exact_mut(canaux).enumerate() {
                    if canaux == 1 { c[0] = (g[i] + d[i]) * 0.5; } else { c.fill(0.0); c[0] = g[i]; c[1] = d[i]; }
                }
                if let Err(e) = rendu.ReleaseBuffer(n as u32, 0) { break Err(e); }
            }
            tours += 1;
            // la sortie de l'ordinateur a changé (casque branché) : on la suit
            if tours % 128 == 0 && id.is_none() && enumere.GetDefaultAudioEndpoint(eRender, eConsole).and_then(|d| nom_du(&d)).is_ok_and(|n| n != ouverte) { break Ok(()); }
        };
        let _ = client.Stop();
        r
    }
}
