//! Écrit dans l'exe et dans le plugin Windows leur icône, leur nom et leur numéro de version. Un fichier .res, sans outil à installer.
use std::path::Path;

fn u16s(o: &mut Vec<u8>, l: &[u16]) { for v in l { o.extend(v.to_le_bytes()); } }
fn cale(o: &mut Vec<u8>) { while o.len() % 4 != 0 { o.push(0); } }
fn mot(s: &str) -> Vec<u16> { s.encode_utf16().chain([0]).collect() }

/// Une ressource : son genre, son numéro, son contenu.
fn ajoute(o: &mut Vec<u8>, genre: u16, id: u16, d: &[u8]) {
    o.extend((d.len() as u32).to_le_bytes());
    o.extend(32u32.to_le_bytes());
    u16s(o, &[0xFFFF, genre, 0xFFFF, id, 0, 0, 0x1030, 0x0409, 0, 0, 0, 0]);
    o.extend(d);
    cale(o);
}

/// Un bloc de VERSIONINFO : longueur, valeur, texte ou non, nom, puis ses enfants.
fn bloc(nom: &str, valeur: &[u8], texte: bool, enfants: &[Vec<u8>]) -> Vec<u8> {
    let mut o = Vec::new();
    u16s(&mut o, &[0, if texte { valeur.len() / 2 } else { valeur.len() } as u16, texte as u16]);
    u16s(&mut o, &mot(nom));
    cale(&mut o);
    o.extend(valeur);
    for e in enfants { cale(&mut o); o.extend(e); }
    let n = (o.len() as u16).to_le_bytes();
    o[..2].copy_from_slice(&n);
    o
}

fn version(description: &str, fichier: &str, dll: bool) -> Vec<u8> {
    let v = env!("CARGO_PKG_VERSION");
    let n: Vec<u32> = v.split('.').map(|x| x.parse().unwrap()).collect();
    let (h, b) = (n[0] << 16 | n[1], n[2] << 16);
    let fixe: Vec<u8> = [0xFEEF04BDu32, 0x10000, h, b, h, b, 0x3F, 0, 0x40004, if dll { 2 } else { 1 }, 0, 0, 0].iter().flat_map(|x| x.to_le_bytes()).collect();
    let chaines: Vec<Vec<u8>> = [("CompanyName", "Pure Art Maker"), ("FileDescription", description), ("FileVersion", v), ("InternalName", fichier), ("LegalCopyright", "Pure Art Maker"), ("OriginalFilename", fichier), ("ProductName", "Peace Melody"), ("ProductVersion", v)]
        .iter().map(|(k, v)| bloc(k, &mot(v).iter().flat_map(|x| x.to_le_bytes()).collect::<Vec<_>>(), true, &[])).collect();
    bloc("VS_VERSION_INFO", &fixe, false, &[
        bloc("StringFileInfo", &[], true, &[bloc("040904B0", &[], true, &chaines)]),
        bloc("VarFileInfo", &[], true, &[bloc("Translation", &[0x09, 0x04, 0xB0, 0x04], false, &[])]),
    ])
}

const MANIFESTE: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<assembly xmlns="urn:schemas-microsoft-com:asm.v1" manifestVersion="1.0">
<dependency><dependentAssembly><assemblyIdentity type="win32" name="Microsoft.Windows.Common-Controls" version="6.0.0.0" processorArchitecture="*" publicKeyToken="6595b64144ccf1df" language="*"/></dependentAssembly></dependency>
<trustInfo xmlns="urn:schemas-microsoft-com:asm.v3"><security><requestedPrivileges><requestedExecutionLevel level="asInvoker" uiAccess="false"/></requestedPrivileges></security></trustInfo>
<compatibility xmlns="urn:schemas-microsoft-com:compatibility.v1"><application><supportedOS Id="{8e0f7a12-bfb3-4fe8-b9a5-48fd50a15a9a}"/></application></compatibility>
</assembly>"#;

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=assets/icone.ico");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") { return; }
    let dossier = std::env::var("OUT_DIR").unwrap();
    for (nom, description, fichier, dll) in [("PeaceMelody", "Peace Melody", "PeaceMelody.exe", false), ("Installer", "Peace Melody Installer", "Installer.exe", false), ("plugin", "Peace Melody VST3", "Peace Melody.vst3", true)] {
        let mut o = Vec::new();
        ajoute(&mut o, 0, 0, &[]);
        // la première ressource, vide, annonce un fichier 32 bits
        o[16..32].fill(0);
        ajoute(&mut o, 16, 1, &version(description, fichier, dll));
        if !dll {
            ajoute(&mut o, 24, 1, MANIFESTE.as_bytes());
            if let Ok(ico) = std::fs::read("assets/icone.ico") {
                let n = u16::from_le_bytes([ico[4], ico[5]]) as usize;
                let mut groupe = ico[..6].to_vec();
                for k in 0..n {
                    let e = &ico[6 + k * 16..][..16];
                    let (taille, debut) = (u32::from_le_bytes(e[8..12].try_into().unwrap()) as usize, u32::from_le_bytes(e[12..].try_into().unwrap()) as usize);
                    ajoute(&mut o, 3, k as u16 + 1, &ico[debut..debut + taille]);
                    groupe.extend(&e[..12]);
                    groupe.extend((k as u16 + 1).to_le_bytes());
                }
                ajoute(&mut o, 14, 1, &groupe);
            }
        }
        let f = Path::new(&dossier).join(format!("{nom}.res"));
        std::fs::write(&f, o).unwrap();
        println!("cargo:rustc-link-arg-{}={}", if dll { "cdylib".into() } else { format!("bin={nom}") }, f.display());
    }
    println!("cargo:rustc-link-arg-bins=/MANIFEST:NO");
    // Windows ne prend ses DLL que dans son propre dossier, jamais une fausse posée à côté dans Téléchargements
    println!("cargo:rustc-link-arg-bins=/DEPENDENTLOADFLAG:0x800");
    // les éditions N de Windows n'ont pas ces deux-là : ils ne servent qu'aux vidéos, et tout le reste marche sans eux
    for a in ["/DELAYLOAD:mfplat.dll", "/DELAYLOAD:mfreadwrite.dll", "delayimp.lib"] { println!("cargo:rustc-link-arg-bins={a}"); }
}
