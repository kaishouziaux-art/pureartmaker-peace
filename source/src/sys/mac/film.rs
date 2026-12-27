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
use std::path::Path;
use std::ptr::{NonNull, null, null_mut};
use std::time::{Duration, Instant};

pub struct Film { w: Retained<AVAssetWriter>, video: Retained<AVAssetWriterInput>, piste: Retained<AVAssetWriterInput>, adapte: Retained<AVAssetWriterInputPixelBufferAdaptor>, pcm: CFRetained<CMFormatDescription>, l: usize, h: usize, image: i64, ech: i64, nv: Vec<u8> }

const SR: i32 = 48_000;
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
            let film = Film { w, video, piste, adapte, pcm, l, h, image: 0, ech: 0, nv: vec![0; l * h * 3 / 2] };
            if !film.w.startWriting() { return Err(film.erreur()); }
            film.w.startSessionAtSourceTime(CMTime::new(0, 60));
            Ok(film)
        }
    }

    fn erreur(&self) -> String { unsafe { self.w.error() }.map_or("AVFoundation".into(), |e| e.localizedDescription().to_string()) }

    /// Apple encode à son rythme : on attend qu'il ait de la place.
    fn attend(&self, i: &AVAssetWriterInput) -> Fini {
        let debut = Instant::now();
        while !unsafe { i.isReadyForMoreMediaData() } {
            if unsafe { self.w.status() } != AVAssetWriterStatus::Writing || debut.elapsed() > Duration::from_secs(30) { return Err(self.erreur()); }
            std::thread::sleep(Duration::from_micros(500));
        }
        Ok(())
    }

    /// Une image RVB, 60 par seconde.
    pub fn image(&mut self, rgba: &[u8]) -> Fini {
        nv12(rgba, self.l, self.h, &mut self.nv);
        self.attend(&self.video)?;
        autoreleasepool(|_| unsafe {
            let mut b = null_mut();
            CVPixelBufferPool::create_pixel_buffer(None, &*self.adapte.pixelBufferPool().ok_or_else(|| self.erreur())?, NonNull::from(&mut b));
            let b = CFRetained::from_raw(NonNull::new(b).ok_or_else(|| self.erreur())?);
            CVPixelBufferLockBaseAddress(&b, CVPixelBufferLockFlags(0));
            let (y, uv) = self.nv.split_at(self.l * self.h);
            for (k, plan) in [y, uv].into_iter().enumerate() {
                // la carte aligne parfois les lignes : chacune se copie à sa place
                let (o, pas) = (CVPixelBufferGetBaseAddressOfPlane(&b, k) as *mut u8, CVPixelBufferGetBytesPerRowOfPlane(&b, k));
                for (i, ligne) in plan.chunks_exact(self.l).enumerate() { std::ptr::copy_nonoverlapping(ligne.as_ptr(), o.add(i * pas), self.l); }
            }
            CVPixelBufferUnlockBaseAddress(&b, CVPixelBufferLockFlags(0));
            let quand = CMTime::new(self.image, 60);
            self.image += 1;
            if self.adapte.appendPixelBuffer_withPresentationTime(&b, quand) { Ok(()) } else { Err(self.erreur()) }
        })
    }

    pub fn son(&mut self, g: &[f32], d: &[f32]) -> Fini {
        let o: Vec<i16> = g.iter().zip(d).flat_map(|(a, b)| [*a, *b]).map(|v| (v.clamp(-1.0, 1.0) * 32767.0) as i16).collect();
        self.attend(&self.piste)?;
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
            if self.piste.appendSampleBuffer(&e) { Ok(()) } else { Err(self.erreur()) }
        })
    }

    pub fn ferme(self) -> Fini {
        autoreleasepool(|_| unsafe {
            self.video.markAsFinished();
            self.piste.markAsFinished();
            let (tx, rx) = std::sync::mpsc::channel();
            self.w.finishWritingWithCompletionHandler(&block2::RcBlock::new(move || { let _ = tx.send(()); }));
            let _ = rx.recv_timeout(Duration::from_secs(120));
            if self.w.status() == AVAssetWriterStatus::Completed { Ok(()) } else { Err(self.erreur()) }
        })
    }
}
