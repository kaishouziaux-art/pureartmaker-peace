//! Les claviers Bluetooth sur Windows. Seul WinRT les entend, et en ouvrir un qui est éteint prend plusieurs secondes : ils ont leur propre fil, que personne n'attend.
use crate::midi::{Oreille, messages};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering::Relaxed};
use std::time::{Duration, Instant};
use windows::Devices::Enumeration::DeviceInformation;
use windows::Devices::Midi::{MidiInPort, MidiMessageReceivedEventArgs};
use windows::Foundation::TypedEventHandler;
use windows::Storage::Streams::DataReader;
use windows::Win32::System::Com::{COINIT_MULTITHREADED, CoInitializeEx};
use windows::core::{HSTRING, Ref, Result};

/// Une entrée ouverte. `parle` : la seconde de son dernier message.
struct Clavier { id: HSTRING, nom: String, k: usize, port: MidiInPort, jeton: i64, parle: Arc<AtomicU64> }
impl Drop for Clavier { fn drop(&mut self) { let _ = self.port.RemoveMessageReceived(self.jeton); let _ = self.port.Close(); } }

/// Les claviers que Windows connaît, allumés ou non. Ceux à fil y sont aussi : on les laisse, ils sont déjà ouverts ailleurs.
fn connus() -> Result<Vec<(HSTRING, String)>> {
    let l = DeviceInformation::FindAllAsyncAqsFilter(&MidiInPort::GetDeviceSelector()?)?.join()?;
    Ok(l.into_iter().filter_map(|d| Some((d.Id().ok()?, d.Name().ok()?.to_string()))).filter(|x| { let id = x.0.to_string().to_lowercase(); id.contains("#midii_") && id.contains(".ble") }).collect())
}

fn ouvre(id: HSTRING, nom: &str, port: MidiInPort, k: usize, debut: Instant, o: &Arc<Oreille>) -> Result<Clavier> {
    let parle = Arc::new(AtomicU64::new(debut.elapsed().as_secs()));
    let (o, p) = (o.clone(), parle.clone());
    let jeton = port.MessageReceived(&TypedEventHandler::new(move |_, a: Ref<MidiMessageReceivedEventArgs>| {
        let b = a.ok()?.Message()?.RawData()?;
        let mut m = vec![0; b.Length()? as usize];
        DataReader::FromBuffer(&b)?.ReadBytes(&mut m)?;
        p.store(debut.elapsed().as_secs(), Relaxed);
        messages(&m, |m| o.recoit(k, m));
        Ok(())
    }))?;
    // « FP-30X MIDI (Bluetooth MIDI IN) »
    Ok(Clavier { id, nom: nom.split(" (Bluetooth").next().unwrap_or(nom).into(), k, port, jeton, parle })
}

pub fn ecoute(o: Arc<Oreille>, arret: Arc<AtomicBool>) {
    let _ = std::thread::Builder::new().name("bluetooth".into()).spawn(move || {
        unsafe { let _ = CoInitializeEx(None, COINIT_MULTITHREADED); }
        // des numéros à part : ceux des claviers à fil partent de zéro
        let (debut, mut suivant, mut ouverts) = (Instant::now(), 1 << 20, Vec::<Clavier>::new());
        while !arret.load(Relaxed) {
            let l = connus().unwrap_or_default();
            ouverts.retain(|c| l.iter().any(|x| x.0 == c.id));
            for (id, nom) in l {
                let place = ouverts.iter().position(|c| c.id == id);
                // éteint puis rallumé, un clavier laisse son entrée sourde, sans rien dire : après trente secondes de silence, on en prend une neuve
                if place.is_some_and(|i| debut.elapsed().as_secs() < ouverts[i].parle.load(Relaxed) + 30) { continue; }
                let neuve = MidiInPort::FromIdAsync(&id).and_then(|f| f.join());
                // la neuve garde le numéro de l'ancienne : un accord tenu n'est pas coupé
                let k = place.map_or_else(|| { suivant += 1; suivant }, |i| ouverts.remove(i).k);
                // elle a pu être refusée parce que l'ancienne tenait encore le clavier
                let neuve = if place.is_some() { neuve.or_else(|_| MidiInPort::FromIdAsync(&id).and_then(|f| f.join())) } else { neuve };
                if let Ok(c) = neuve.and_then(|port| ouvre(id, &nom, port, k, debut, &o)) { ouverts.push(c); }
            }
            o.montre(1, ouverts.iter().map(|c| (c.k, c.nom.clone())).collect(), None);
            for _ in 0..100 { if !arret.load(Relaxed) { std::thread::sleep(Duration::from_millis(100)); } }
        }
    });
}
