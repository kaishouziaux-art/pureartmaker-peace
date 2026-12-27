//! Écrit un MP4 (H.264 et AAC) avec ce que le Mac a déjà : AVFoundation.
use crate::app::export::nv12;
use objc2::rc::{Retained, autoreleasepool};
use objc2::runtime::AnyObject;
use objc2::AnyThread;
use objc2_av_foundation::*;
use objc2_avf_audio::{AVEncoderBitRateKey, AVFormatIDKey, AVNumberOfChannelsKey, AVSampleRateKey};
use objc2_core_audio_types::AudioStreamBasicDescription;
use objc2_core_foundation::{CFRetained, CFString};
use objc2_core_media::*;
use objc2_core_video::*;
use objc2_foundation::*;
use std::collections::VecDeque;
use std::path::Path;
use std::ptr::{NonNull, null, null_mut};
use std::time::{Duration, Instant};

pub struct Film {
    w: Retained<AVAssetWriter>, video: Retained<AVAssetWriterInput>, piste: Retained<AVAssetWriterInput>, adapte: Retained<AVAssetWriterInputPixelBufferAdaptor>, pcm: CFRetained<CMFormatDescription>, l: usize, h: usize, image: i64, ech: i64, nv: Vec<u8>,
    /// Ce qu'Apple n'a pas encore pris : les images avec leur numéro, et les sons.
    images: VecDeque<(CFRetained<CVPixelBuffer>, i64)>, sons: VecDeque<CFRetained<CMSampleBuffer>>,
    /// Combien d'images peuvent attendre.
    reserve: usize,
}

const SR: i32 = 48_000;
/// Au plus deux secondes d'images en réserve.
const RESERVE: usize = 128;
type Fini = Result<(), String>;

fn reglages(l: &[(&NSString, &AnyObject)]) -> Retained<NSDictionary<NSString, AnyObject>> {
    let (c, v): (Vec<_>, Vec<_>) = l.iter().copied().unzip();
    NSDictionary::from_slices(&c, &v)
}
fn cle(s: &CFString) -> &NSString { s.as_ref() }

impl Film {
    pub fn ouvre(chemin: &Path, l: u32, h: u32) -> Result<Film, String> { autoreleasepool(|_| unsafe { Film::cree(chemin, l as usize, h as usize) }) }

    unsafe fn cree(chemin: &Path, l: usize, h: usize) -> Result<Film, String> {
        // un ancien brouillon au même nom : Apple refuserait d'écrire par-dessus
        let _ = std::fs::remove_file(chemin);
        unsafe {
            let n = NSNumber::new_usize;
            let e = |x: Option<&'static NSString>| x.ok_or("AVFoundation");
            let couleurs = reglages(&[(e(AVVideoColorPrimariesKey)?, e(AVVideoColorPrimaries_ITU_R_709_2)?), (e(AVVideoTransferFunctionKey)?, e(AVVideoTransferFunction_ITU_R_709_2)?), (e(AVVideoYCbCrMatrixKey)?, e(AVVideoYCbCrMatrix_ITU_R_709_2)?)]);
            let debit = reglages(&[(e(AVVideoAverageBitRateKey)?, &n(16_000_000)), (e(AVVideoExpectedSourceFrameRateKey)?, &n(60)), (e(AVVideoMaxKeyFrameIntervalKey)?, &n(120)), (e(AVVideoProfileLevelKey)?, e(AVVideoProfileLevelH264HighAutoLevel)?)]);
            let image = reglages(&[(e(AVVideoCodecKey)?, e(AVVideoCodecTypeH264)?), (e(AVVideoWidthKey)?, &n(l)), (e(AVVideoHeightKey)?, &n(h)), (e(AVVideoColorPropertiesKey)?, &couleurs), (e(AVVideoCompressionPropertiesKey)?, &debit)]);
            let son = reglages(&[(e(AVFormatIDKey)?, &n(u32::from_be_bytes(*b"aac ") as usize)), (e(AVSampleRateKey)?, &NSNumber::new_f64(SR as f64)), (e(AVNumberOfChannelsKey)?, &n(2)), (e(AVEncoderBitRateKey)?, &n(192_000))]);
            let source = reglages(&[(cle(kCVPixelBufferPixelFormatTypeKey), &n(u32::from_be_bytes(*b"420v") as usize)), (cle(kCVPixelBufferWidthKey), &n(l)), (cle(kCVPixelBufferHeightKey), &n(h))]);

            let ou = NSURL::fileURLWithPath(&NSString::from_str(&chemin.to_string_lossy()));
            let w = AVAssetWriter::initWithURL_fileType_error(AVAssetWriter::alloc(), &ou, e(AVFileTypeMPEG4)?).map_err(|e| e.localizedDescription().to_string())?;
            let piste = |genre, r: &NSDictionary<NSString, AnyObject>| { let i = AVAssetWriterInput::initWithMediaType_outputSettings(AVAssetWriterInput::alloc(), genre, Some(r)); i.setExpectsMediaDataInRealTime(false); w.addInput(&i); i };
            let (video, piste) = (piste(e(AVMediaTypeVideo)?, &image), piste(e(AVMediaTypeAudio)?, &son));
            let adapte = AVAssetWriterInputPixelBufferAdaptor::initWithAssetWriterInput_sourcePixelBufferAttributes(AVAssetWriterInputPixelBufferAdaptor::alloc(), &video, Some(&source));

            let mut f = AudioStreamBasicDescription { mSampleRate: SR as f64, mFormatID: u32::from_be_bytes(*b"lpcm"), mFormatFlags: 4 | 8, mBytesPerPacket: 4, mFramesPerPacket: 1, mBytesPerFrame: 4, mChannelsPerFrame: 2, mBitsPerChannel: 16, mReserved: 0 };
            let mut pcm: *const CMFormatDescription = null();
            CMAudioFormatDescriptionCreate(None, NonNull::from(&mut f), 0, null(), 0, null(), None, NonNull::from(&mut pcm));
            let pcm = CFRetained::from_raw(NonNull::new(pcm as *mut _).ok_or("CoreMedia")?);
            let film = Film { w, video, piste, adapte, pcm, l, h, image: 0, ech: 0, nv: vec![0; l * h * 3 / 2], images: VecDeque::new(), sons: VecDeque::new(), reserve: 8 };
            if !film.w.startWriting() { return Err(film.erreur()); }
            film.w.startSessionAtSourceTime(CMTime::new(0, 60));
            Ok(film)
        }
    }

    /// Ce qu'Apple reproche, et où on en était.
    fn erreur(&self) -> String {
        let (e, prets) = unsafe { (self.w.error(), (self.video.isReadyForMoreMediaData(), self.piste.isReadyForMoreMediaData())) };
        format!("AVFoundation : {}, statut {:?}, {} images dont {} en réserve, {} sons en réserve, prêts {prets:?}", e.map_or("rien".into(), |e| format!("{e:?}")), unsafe { self.w.status() }, self.image, self.images.len(), self.sons.len())
    }

    /// Donne tout ce qu'Apple veut bien prendre. Vrai : quelque chose est passé.
    unsafe fn donne(&mut self) -> Result<bool, String> {
        let avant = self.images.len() + self.sons.len();
        unsafe {
            while let Some((b, k)) = self.images.front() && self.video.isReadyForMoreMediaData() {
                if !self.adapte.appendPixelBuffer_withPresentationTime(b, CMTime::new(*k, 60)) { return Err(self.erreur()); }
                self.images.pop_front();
            }
            while let Some(s) = self.sons.front() && self.piste.isReadyForMoreMediaData() {
                if !self.piste.appendSampleBuffer(s) { return Err(self.erreur()); }
                self.sons.pop_front();
            }
            if self.w.status() != AVAssetWriterStatus::Writing { return Err(self.erreur()); }
        }
        Ok(self.images.len() + self.sons.len() < avant)
    }

    /// Attend jusqu'à ce que `pret` le dise. Apple range l'image et le son ensemble : il fait patienter l'un tant que l'autre est en retard. N'attendre que l'un des deux bloquerait tout.
    fn attend(&mut self, mut pret: impl FnMut(&mut Film) -> bool) -> Fini {
        let mut depuis = Instant::now();
        loop {
            if autoreleasepool(|_| unsafe { self.donne() })? { depuis = Instant::now(); }
            if pret(self) { return Ok(()); }
            // plus rien ne passe : il veut entendre la suite avant de prendre une image
            if self.reserve < RESERVE && depuis.elapsed() > Duration::from_secs(1) { self.reserve *= 2; depuis = Instant::now(); }
            if depuis.elapsed() > Duration::from_secs(30) { return Err(self.erreur()); }
            std::thread::sleep(Duration::from_micros(500));
        }
    }

    /// Une image RVB, 60 par seconde.
    pub fn image(&mut self, rgba: &[u8]) -> Fini {
        nv12(rgba, self.l, self.h, &mut self.nv);
        autoreleasepool(|_| unsafe {
            let mut b = null_mut();
            CVPixelBufferPool::create_pixel_buffer(None, &*self.adapte.pixelBufferPool().ok_or_else(|| self.erreur())?, NonNull::from(&mut b));
            let b = CFRetained::from_raw(NonNull::new(b).ok_or_else(|| self.erreur())?);
            CVPixelBufferLockBaseAddress(&b, CVPixelBufferLockFlags(0));
            let (y, uv) = self.nv.split_at(self.l * self.h);
            for (k, plan) in [y, uv].into_iter().enumerate() {
                // la carte aligne parfois les lignes : chacune se copie à sa place
                let (o, pas) = (CVPixelBufferGetBaseAddressOfPlane(&b, k) as *mut u8, CVPixelBufferGetBytesPerRowOfPlane(&b, k));
                if o.is_null() { return Err(self.erreur()); }
                for (i, ligne) in plan.chunks_exact(self.l).enumerate() { std::ptr::copy_nonoverlapping(ligne.as_ptr(), o.add(i * pas), self.l); }
            }
            CVPixelBufferUnlockBaseAddress(&b, CVPixelBufferLockFlags(0));
            self.images.push_back((b, self.image));
            self.image += 1;
            Ok::<_, String>(())
        })?;
        self.attend(|f| f.images.len() < f.reserve)
    }

    pub fn son(&mut self, g: &[f32], d: &[f32]) -> Fini {
        let o: Vec<i16> = g.iter().zip(d).flat_map(|(a, b)| [*a, *b]).map(|v| (v.clamp(-1.0, 1.0) * 32767.0) as i16).collect();
        autoreleasepool(|_| unsafe {
            let n = o.len() * 2;
            let mut b = null_mut();
            CMBlockBuffer::create_with_memory_block(None, null_mut(), n, None, null(), 0, n, kCMBlockBufferAssureMemoryNowFlag, NonNull::from(&mut b));
            let b = CFRetained::from_raw(NonNull::new(b).ok_or("CoreMedia")?);
            CMBlockBuffer::replace_data_bytes(NonNull::from(&o[..]).cast(), &b, 0, n);
            let mut e = null_mut();
            CMAudioSampleBufferCreateReadyWithPacketDescriptions(None, &b, &self.pcm, g.len() as isize, CMTime::new(self.ech, SR), null(), NonNull::from(&mut e));
            let e = CFRetained::from_raw(NonNull::new(e).ok_or("CoreMedia")?);
            self.ech += g.len() as i64;
            self.sons.push_back(e);
            self.donne().map(|_| ())
        })
    }

    pub fn ferme(mut self) -> Fini {
        // une piste finie le dit tout de suite : elle ne fait plus attendre l'autre
        let (mut image, mut son) = (false, false);
        self.attend(|f| unsafe {
            if !image && f.images.is_empty() { f.video.markAsFinished(); image = true; }
            if !son && f.sons.is_empty() { f.piste.markAsFinished(); son = true; }
            image && son
        })?;
        autoreleasepool(|_| unsafe {
            let (tx, rx) = std::sync::mpsc::channel();
            self.w.finishWritingWithCompletionHandler(&block2::RcBlock::new(move || { let _ = tx.send(()); }));
            let _ = rx.recv_timeout(Duration::from_secs(120));
            if self.w.status() == AVAssetWriterStatus::Completed { Ok(()) } else { Err(self.erreur()) }
        })
    }
}

/// Deux secondes d'image et de son. Dit aussi comment Apple les a prises : utile quand un Mac se bloque.
#[test]
fn deux_secondes() {
    for (l, h) in [(320, 180), (1920, 1080)] {
        let (p, debut) = (std::env::temp_dir().join(format!("peace-melody-essai-{l}.mp4")), Instant::now());
        let mut f = Film::ouvre(&p, l, h).unwrap();
        for k in 0..120usize {
            let image: Vec<u8> = (0..(l * h) as usize).flat_map(|i| [(i / 7 + k * 3) as u8, (i / l as usize + k) as u8, 40, 255]).collect();
            f.image(&image).unwrap();
            let s: Vec<f32> = (0..800).map(|i| ((k * 800 + i) as f32 * 0.03).sin() * 0.3).collect();
            f.son(&s, &s).unwrap();
        }
        let reserve = f.reserve;
        f.ferme().unwrap();
        let poids = std::fs::metadata(&p).unwrap().len();
        println!("film {l} x {h} : {poids} octets en {} ms, {reserve} images en réserve", debut.elapsed().as_millis());
        assert!(poids > 20_000);
        let _ = std::fs::remove_file(p);
    }
}
