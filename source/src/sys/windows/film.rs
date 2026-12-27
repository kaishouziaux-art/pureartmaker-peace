//! Écrit un MP4 (H.264 et AAC) avec ce que Windows a déjà : Media Foundation.
use crate::app::export::nv12;
use std::path::Path;
use windows::Win32::Media::MediaFoundation::*;
use windows::Win32::System::Com::{COINIT_MULTITHREADED, CoInitializeEx};
use windows::Win32::System::LibraryLoader::{LOAD_LIBRARY_SEARCH_SYSTEM32, LoadLibraryExW};
use windows::core::{HSTRING, Result, w};

pub struct Film { w: IMFSinkWriter, video: u32, son: u32, l: u32, h: u32, image: i64, ech: i64 }

const SR: u32 = 48_000;
/// Media Foundation compte en dixièmes de microseconde.
const S: i64 = 10_000_000;

fn dit(e: windows::core::Error) -> String {
    // les éditions N de Windows n'ont pas les codecs
    if matches!(e.code().0 as u32, 0xC00D_5212 | 0xC00D_36B4 | 0x8007_007E) { "Windows N: install the Media Feature Pack".into() } else { format!("{:08X}", e.code().0) }
}

impl Film {
    pub fn ouvre(chemin: &Path, l: u32, h: u32) -> std::result::Result<Film, String> { unsafe { Film::cree(chemin, l, h).map_err(dit) } }

    unsafe fn cree(chemin: &Path, l: u32, h: u32) -> Result<Film> {
        unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
            // les éditions N de Windows ne les ont pas : on le sait ici, avant de s'en servir
            for d in [w!("mfplat.dll"), w!("mfreadwrite.dll")] { LoadLibraryExW(d, None, LOAD_LIBRARY_SEARCH_SYSTEM32)?; }
            MFStartup(MF_VERSION, MFSTARTUP_FULL)?;
            let w = MFCreateSinkWriterFromURL(&HSTRING::from(chemin.as_os_str()), None, None)?;
            let image = |sous: &windows::core::GUID| -> Result<IMFMediaType> {
                let t = MFCreateMediaType()?;
                t.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Video)?;
                t.SetGUID(&MF_MT_SUBTYPE, sous)?;
                t.SetUINT64(&MF_MT_FRAME_SIZE, (l as u64) << 32 | h as u64)?;
                t.SetUINT64(&MF_MT_FRAME_RATE, 60 << 32 | 1)?;
                t.SetUINT64(&MF_MT_PIXEL_ASPECT_RATIO, 1 << 32 | 1)?;
                t.SetUINT32(&MF_MT_INTERLACE_MODE, MFVideoInterlace_Progressive.0 as u32)?;
                t.SetUINT32(&MF_MT_VIDEO_PRIMARIES, MFVideoPrimaries_BT709.0 as u32)?;
                t.SetUINT32(&MF_MT_TRANSFER_FUNCTION, MFVideoTransFunc_709.0 as u32)?;
                t.SetUINT32(&MF_MT_YUV_MATRIX, MFVideoTransferMatrix_BT709.0 as u32)?;
                t.SetUINT32(&MF_MT_VIDEO_NOMINAL_RANGE, MFNominalRange_16_235.0 as u32)?;
                Ok(t)
            };
            let sortie = image(&MFVideoFormat_H264)?;
            sortie.SetUINT32(&MF_MT_AVG_BITRATE, 16_000_000)?;
            sortie.SetUINT32(&MF_MT_MPEG2_PROFILE, eAVEncH264VProfile_High.0 as u32)?;
            let video = w.AddStream(&sortie)?;
            let son = |sous: &windows::core::GUID| -> Result<IMFMediaType> {
                let t = MFCreateMediaType()?;
                t.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Audio)?;
                t.SetGUID(&MF_MT_SUBTYPE, sous)?;
                t.SetUINT32(&MF_MT_AUDIO_BITS_PER_SAMPLE, 16)?;
                t.SetUINT32(&MF_MT_AUDIO_SAMPLES_PER_SECOND, SR)?;
                t.SetUINT32(&MF_MT_AUDIO_NUM_CHANNELS, 2)?;
                Ok(t)
            };
            let aac = son(&MFAudioFormat_AAC)?;
            aac.SetUINT32(&MF_MT_AUDIO_AVG_BYTES_PER_SECOND, 24_000)?;
            let piste = w.AddStream(&aac)?;
            w.SetInputMediaType(video, &image(&MFVideoFormat_NV12)?, None)?;
            let pcm = son(&MFAudioFormat_PCM)?;
            pcm.SetUINT32(&MF_MT_AUDIO_BLOCK_ALIGNMENT, 4)?;
            pcm.SetUINT32(&MF_MT_AUDIO_AVG_BYTES_PER_SECOND, SR * 4)?;
            w.SetInputMediaType(piste, &pcm, None)?;
            w.BeginWriting()?;
            Ok(Film { w, video, son: piste, l, h, image: 0, ech: 0 })
        }
    }

    unsafe fn donne(&self, piste: u32, n: usize, quand: i64, duree: i64, remplit: impl FnOnce(&mut [u8])) -> Result<()> {
        unsafe {
            let b = MFCreateMemoryBuffer(n as u32)?;
            let mut p = std::ptr::null_mut();
            b.Lock(&mut p, None, None)?;
            remplit(std::slice::from_raw_parts_mut(p, n));
            b.Unlock()?;
            b.SetCurrentLength(n as u32)?;
            let e = MFCreateSample()?;
            e.AddBuffer(&b)?;
            e.SetSampleTime(quand)?;
            e.SetSampleDuration(duree)?;
            self.w.WriteSample(piste, &e)
        }
    }

    /// Une image RVB, 60 par seconde.
    pub fn image(&mut self, rgba: &[u8]) -> std::result::Result<(), String> {
        let (l, h) = (self.l as usize, self.h as usize);
        let quand = self.image * S / 60;
        self.image += 1;
        unsafe { self.donne(self.video, l * h * 3 / 2, quand, S / 60, |o| nv12(rgba, l, h, o)) }.map_err(dit)
    }

    pub fn son(&mut self, g: &[f32], d: &[f32]) -> std::result::Result<(), String> {
        let quand = self.ech * S / SR as i64;
        self.ech += g.len() as i64;
        unsafe {
            self.donne(self.son, g.len() * 4, quand, g.len() as i64 * S / SR as i64, |o| for ((c, a), b) in o.chunks_exact_mut(4).zip(g).zip(d) {
                for (o, v) in c.chunks_exact_mut(2).zip([a, b]) { o.copy_from_slice(&((v.clamp(-1.0, 1.0) * 32767.0) as i16).to_le_bytes()); }
            })
        }.map_err(dit)
    }

    pub fn ferme(self) -> std::result::Result<(), String> { unsafe { self.w.Finalize() }.map_err(dit) }
}
