//! Metal, pour le Mac : puces Apple et Intel. Les mêmes nuanceurs que Windows ; Metal n'a pas de variables globales, alors on les enferme dans une structure.
use super::gpu::*;
use objc2::rc::{Retained, autoreleasepool};
use objc2::runtime::ProtocolObject;
use objc2_core_foundation::CGSize;
use objc2_core_graphics::{CGColorSpace, kCGColorSpaceSRGB};
use objc2_foundation::NSString;
use objc2_metal::*;
use objc2_quartz_core::{CAMetalDrawable, CAMetalLayer};
use std::collections::HashMap;
use std::ffi::c_void;
use std::ptr::NonNull;
use std::sync::{Arc, atomic::{AtomicBool, Ordering::Relaxed}};

const ENTETE: &str = r#"
#include <metal_stdlib>
using namespace metal;
#define vec2 float2
#define vec3 float3
#define vec4 float4
#define arctan atan2
#define smoothstep lisse
#define tex0(p, l) t0.sample(sc, p, level(l))
#define tex1(p, l) t1.sample(sc, p, level(l))
#define tex2(p, l) t2.sample(sr, p, level(l))
#define tex3(p, l) t3.sample(sc, p, level(l))
#define tex4(p, l) t4.sample(sc, p, level(l))
constexpr sampler sc(address::clamp_to_edge, filter::linear, mip_filter::linear);
constexpr sampler sr(address::repeat, filter::linear, mip_filter::linear);
struct F { float4 r, a, b, c, d; };
struct V { float4 pos [[position]]; float2 p [[user(l0)]]; float2 q [[user(l1)]]; float4 r [[user(l2), flat]]; float4 a [[user(l3), flat]]; float4 b [[user(l4), flat]]; float4 c [[user(l5), flat]]; float4 d [[user(l6), flat]]; };
static inline float lisse(float a, float b, float x) { float t = clamp((x - a) / (b - a), 0.0f, 1.0f); return t * t * (3.0f - 2.0f * t); }
struct N {
    constant float4* u; texture2d<float> t0; texture2d<float> t1; texture2d<float> t2; texture2d<float> t3; texture2d<float> t4;
"#;

const PIED: &str = r#"
};
vertex V vs_plein(uint i [[vertex_id]]) {
    V v; v.p = float2(float((i << 1) & 2), float(i & 2)); v.q = v.p * 2.0f - 1.0f; v.pos = float4(v.p.x * 2.0f - 1.0f, 1.0f - v.p.y * 2.0f, 0.0f, 1.0f);
    v.r = float4(0.0f); v.a = float4(0.0f); v.b = float4(0.0f); v.c = float4(0.0f); v.d = float4(0.0f); return v;
}
vertex V vs_formes(uint i [[vertex_id]], uint n [[instance_id]], constant float4* u [[buffer(0)]], const device F* f [[buffer(1)]]) {
    F o = f[n]; V v; float2 k = float2((i == 1 || i == 2 || i == 4) ? 1.0f : -1.0f, (i == 2 || i == 4 || i == 5) ? 1.0f : -1.0f);
    float2 l = k * o.r.zw; float co = cos(o.a.x), si = sin(o.a.x);
    v.p = (o.r.xy + float2(l.x * co - l.y * si, l.x * si + l.y * co)) / u[0].xy; v.q = k; v.r = o.r; v.a = o.a; v.b = o.b; v.c = o.c; v.d = o.d;
    v.pos = float4(v.p.x * 2.0f - 1.0f, 1.0f - v.p.y * 2.0f, 0.0f, 1.0f); return v;
}
fragment float4 ps(V v [[stage_in]], constant float4* u [[buffer(0)]], texture2d<float> t0 [[texture(0)]], texture2d<float> t1 [[texture(1)]], texture2d<float> t2 [[texture(2)]], texture2d<float> t3 [[texture(3)]], texture2d<float> t4 [[texture(4)]]) {
    N n = { u, t0, t1, t2, t3, t4 };
    return n.peint(v.p, v.q, v.r, v.a, v.b, v.c, v.d);
}
"#;

type Objet<T> = Retained<ProtocolObject<T>>;
struct Texture { tex: Objet<dyn MTLTexture>, l: u32, h: u32, f: Format, cible: bool }

pub struct Metal {
    dev: Objet<dyn MTLDevice>,
    file: Objet<dyn MTLCommandQueue>,
    /// La couche de la fenêtre, et si une autre fenêtre la recouvre.
    couche: Option<(Retained<CAMetalLayer>, Arc<AtomicBool>)>,
    dim: (u32, u32),
    textures: Vec<Option<Texture>>,
    /// Pour les places vides : un nuanceur déclare toujours cinq images.
    vide: Objet<dyn MTLTexture>,
    progs: Vec<Objet<dyn MTLFunction>>,
    sommets: [Objet<dyn MTLFunction>; 2],
    /// Un réglage de la carte par programme, format, forme et mélange.
    etats: HashMap<(Prog, usize, bool, bool), Objet<dyn MTLRenderPipelineState>>,
    ordres: Option<Objet<dyn MTLCommandBuffer>>,
    /// L'image à montrer. Some(None) : le Mac n'en a pas, et chaque demande peut bloquer une seconde ; on attend le tour suivant.
    ecran: Option<Option<Objet<dyn CAMetalDrawable>>>,
    /// Rien n'est encore peint sur l'image à montrer.
    neuf: bool,
}

const FORMES: usize = 4096;
const ECRAN: MTLPixelFormat = MTLPixelFormat::BGRA8Unorm;
fn format(f: Format) -> (MTLPixelFormat, usize) { match f { Format::Rgba8 => (MTLPixelFormat::RGBA8Unorm, 4), Format::R8 => (MTLPixelFormat::R8Unorm, 1), Format::Rgba16f => (MTLPixelFormat::RGBA16Float, 8) } }
fn octets<T>(v: &[T]) -> (NonNull<c_void>, usize) { (NonNull::from(v).cast(), size_of_val(v)) }

fn image(dev: &ProtocolObject<dyn MTLDevice>, l: u32, h: u32, f: Format, cible: bool) -> Option<Objet<dyn MTLTexture>> {
    let d = unsafe { MTLTextureDescriptor::texture2DDescriptorWithPixelFormat_width_height_mipmapped(format(f).0, l as usize, h as usize, !cible && f == Format::Rgba8) };
    d.setStorageMode(if cible { MTLStorageMode::Private } else { MTLStorageMode::Managed });
    d.setUsage(if cible { MTLTextureUsage::ShaderRead | MTLTextureUsage::RenderTarget } else { MTLTextureUsage::ShaderRead });
    dev.newTextureWithDescriptor(&d)
}

impl Metal {
    /// Sans fenêtre, on ne dessine que dans des textures.
    pub fn nouveau(couche: Option<(Retained<CAMetalLayer>, Arc<AtomicBool>)>) -> Result<Metal, String> {
        let dev = MTLCreateSystemDefaultDevice().ok_or("Metal")?;
        let file = dev.newCommandQueue().ok_or("Metal")?;
        let source = format!("{ENTETE}{COMMUN}vec4 peint(vec2 p, vec2 q, vec4 r, vec4 a, vec4 b, vec4 c, vec4 d) {{ return b; }}{PIED}");
        let l = dev.newLibraryWithSource_options_error(&NSString::from_str(&source), None).map_err(|e| e.localizedDescription().to_string())?;
        let f = |n: &str| l.newFunctionWithName(&NSString::from_str(n)).ok_or("Metal");
        let (sommets, vide) = ([f("vs_plein")?, f("vs_formes")?], image(&dev, 1, 1, Format::R8, true).ok_or("Metal")?);
        if let Some((c, _)) = &couche {
            c.setDevice(Some(&dev));
            c.setPixelFormat(ECRAN);
            // les écrans Mac montrent plus de couleurs que nos photos : sans cela, les verts deviendraient fluo
            let couleurs = unsafe { CGColorSpace::with_name(Some(kCGColorSpaceSRGB)) };
            c.setColorspace(couleurs.as_deref());
        }
        Ok(Metal { dev, file, couche, dim: (0, 0), textures: Vec::new(), vide, progs: Vec::new(), sommets, etats: HashMap::new(), ordres: None, ecran: None, neuf: false })
    }

    fn ordres(&mut self) -> Option<Objet<dyn MTLCommandBuffer>> {
        if self.ordres.is_none() { self.ordres = self.file.commandBuffer(); }
        self.ordres.clone()
    }

    fn etat(&mut self, p: Prog, f: MTLPixelFormat, formes: bool, peint: bool) -> Option<Objet<dyn MTLRenderPipelineState>> {
        let cle = (p, f.0, formes, peint);
        if let Some(e) = self.etats.get(&cle) { return Some(e.clone()); }
        let d = MTLRenderPipelineDescriptor::new();
        d.setVertexFunction(Some(&self.sommets[formes as usize]));
        d.setFragmentFunction(Some(&self.progs[p]));
        let c = unsafe { d.colorAttachments().objectAtIndexedSubscript(0) };
        c.setPixelFormat(f);
        if peint {
            c.setBlendingEnabled(true);
            c.setSourceRGBBlendFactor(MTLBlendFactor::One);
            c.setSourceAlphaBlendFactor(MTLBlendFactor::One);
            c.setDestinationRGBBlendFactor(MTLBlendFactor::OneMinusSourceAlpha);
            c.setDestinationAlphaBlendFactor(MTLBlendFactor::OneMinusSourceAlpha);
        }
        let e = self.dev.newRenderPipelineStateWithDescriptor_error(&d).map_err(|e| eprintln!("{}", e.localizedDescription())).ok()?;
        self.etats.insert(cle, e.clone());
        Some(e)
    }

    fn peint(&mut self, cible: Option<Tex>, p: Prog, textures: &[Tex], u: &Uniformes, formes: Option<&[Forme]>, peint: bool) -> Option<()> {
        let (tex, f, l, h, debut) = match cible {
            Some(t) => { let t = self.textures[t].as_ref()?; (t.tex.clone(), format(t.f).0, t.l, t.h, if peint || formes.is_some() { MTLLoadAction::Load } else { MTLLoadAction::DontCare }) }
            None => {
                if self.ecran.is_none() {
                    let (couche, cachee) = self.couche.as_ref()?;
                    // recouverte, la fenêtre ne rend plus au Mac les images déjà montrées : en attendre une figerait le logiciel de musique à la fermeture
                    self.ecran = Some(if cachee.load(Relaxed) { None } else { couche.nextDrawable() });
                    self.neuf = true;
                }
                let debut = if std::mem::take(&mut self.neuf) { MTLLoadAction::Clear } else { MTLLoadAction::Load };
                (self.ecran.as_ref()?.as_ref()?.texture(), ECRAN, self.dim.0, self.dim.1, debut)
            }
        };
        let etat = self.etat(p, f, formes.is_some(), peint)?;
        let passe = MTLRenderPassDescriptor::renderPassDescriptor();
        unsafe {
            let a = passe.colorAttachments().objectAtIndexedSubscript(0);
            a.setTexture(Some(&tex));
            a.setLoadAction(debut);
            a.setStoreAction(MTLStoreAction::Store);
            a.setClearColor(MTLClearColor { red: 0.0, green: 0.0, blue: 0.0, alpha: 1.0 });
            let e = self.ordres()?.renderCommandEncoderWithDescriptor(&passe)?;
            // une image peut être plus petite que prévu pendant un redimensionnement
            let (l, h) = (l.min(tex.width() as u32), h.min(tex.height() as u32));
            e.setViewport(MTLViewport { originX: 0.0, originY: 0.0, width: l as f64, height: h as f64, znear: 0.0, zfar: 1.0 });
            e.setRenderPipelineState(&etat);
            let (o, n) = octets(&u[..]);
            e.setFragmentBytes_length_atIndex(o, n, 0);
            for k in 0..5 { e.setFragmentTexture_atIndex(Some(textures.get(k).and_then(|&t| self.textures[t].as_ref()).map_or(&*self.vide, |t| &*t.tex)), k); }
            match formes {
                None => e.drawPrimitives_vertexStart_vertexCount(MTLPrimitiveType::Triangle, 0, 3),
                Some(f) => {
                    e.setVertexBytes_length_atIndex(o, n, 0);
                    for f in f.chunks(FORMES) {
                        let (o, n) = octets(f);
                        let Some(b) = self.dev.newBufferWithBytes_length_options(o, n, MTLResourceOptions::StorageModeShared) else { break };
                        e.setVertexBuffer_offset_atIndex(Some(&b), 0, 1);
                        e.drawPrimitives_vertexStart_vertexCount_instanceCount(MTLPrimitiveType::Triangle, 0, 6, f.len());
                    }
                }
            }
            e.endEncoding();
        }
        Some(())
    }
}

#[cfg(test)]
mod essais {
    use super::*;
    use crate::vue::nuanceurs as nu;

    /// Chaque nuanceur doit passer sur Metal. On les essaie tous, pour voir toutes les fautes d'un coup.
    #[test]
    fn les_nuanceurs_passent() {
        let mut fautes = String::new();
        let g = Metal::nouveau(None).expect("carte graphique");
        for (nom, s) in [("SCENE", nu::SCENE), ("ECLATS", nu::ECLATS), ("REDUIT", nu::REDUIT), ("MONTE", nu::MONTE), ("RAYONS", nu::RAYONS), ("COULURE", nu::COULURE), ("FINAL", nu::FINAL), ("BRANCHE", nu::BRANCHE), ("INTERFACE", nu::INTERFACE)] {
            let t = std::time::Instant::now();
            let source = NSString::from_str(&format!("{ENTETE}{COMMUN}{s}{PIED}"));
            match g.dev.newLibraryWithSource_options_error(&source, None) {
                Ok(_) => println!("{nom} : {} ms", t.elapsed().as_millis()),
                Err(e) => fautes += &format!("\n=== {nom}\n{}", e.localizedDescription()),
            }
        }
        assert!(fautes.is_empty(), "{fautes}");
    }
}

impl Gpu for Metal {
    fn texture(&mut self, l: u32, h: u32, f: Format, cible: bool, _repete: bool, donnees: Option<&[u8]>) -> Tex {
        let (l, h) = (l.max(1), h.max(1));
        self.textures.push(image(&self.dev, l, h, f, cible).map(|tex| Texture { tex, l, h, f, cible }));
        let t = self.textures.len() - 1;
        if let Some(i) = donnees { self.ecrit(t, 0, 0, l, h, i); }
        t
    }

    fn ecrit(&mut self, t: Tex, x: u32, y: u32, l: u32, h: u32, donnees: &[u8]) {
        let Some(t) = &self.textures[t] else { return };
        let o = format(t.f).1;
        assert!(donnees.len() >= (l * h) as usize * o && x + l <= t.l && y + h <= t.h);
        let zone = MTLRegion { origin: MTLOrigin { x: x as usize, y: y as usize, z: 0 }, size: MTLSize { width: l as usize, height: h as usize, depth: 1 } };
        unsafe { t.tex.replaceRegion_mipmapLevel_withBytes_bytesPerRow(zone, 0, octets(donnees).0, l as usize * o); }
        if !t.cible && t.f == Format::Rgba8 && t.tex.mipmapLevelCount() > 1 {
            let tex = t.tex.clone();
            autoreleasepool(|_| if let Some(e) = self.ordres().and_then(|c| c.blitCommandEncoder()) { e.generateMipmapsForTexture(&tex); e.endEncoding(); });
        }
    }

    fn jette(&mut self, t: Tex) { self.textures[t] = None; }

    fn programme(&mut self, source: &str) -> Prog {
        let s = NSString::from_str(&format!("{ENTETE}{COMMUN}{source}{PIED}"));
        let l = self.dev.newLibraryWithSource_options_error(&s, None).unwrap_or_else(|e| panic!("nuanceur : {}", e.localizedDescription()));
        self.progs.push(l.newFunctionWithName(&NSString::from_str("ps")).expect("nuanceur"));
        self.progs.len() - 1
    }

    // chaque appel range ce qu'Apple prête : sinon la mémoire grossirait à chaque image
    fn dessine(&mut self, cible: Option<Tex>, p: Prog, textures: &[Tex], u: &Uniformes, formes: Option<&[Forme]>, peint: bool) { autoreleasepool(|_| self.peint(cible, p, textures, u, formes, peint)); }

    fn lit(&mut self, t: Tex) -> Vec<u8> {
        let Some(Texture { tex, l, h, f, .. }) = &self.textures[t] else { return Vec::new() };
        let (tex, l, h, o) = (tex.clone(), *l as usize, *h as usize, format(*f).1);
        let n = l * h * o;
        autoreleasepool(|_| {
            let b = self.dev.newBufferWithLength_options(n, MTLResourceOptions::StorageModeShared)?;
            let c = self.ordres()?;
            let e = c.blitCommandEncoder()?;
            unsafe { e.copyFromTexture_sourceSlice_sourceLevel_sourceOrigin_sourceSize_toBuffer_destinationOffset_destinationBytesPerRow_destinationBytesPerImage(&tex, 0, 0, MTLOrigin { x: 0, y: 0, z: 0 }, MTLSize { width: l, height: h, depth: 1 }, &b, 0, l * o, n); }
            e.endEncoding();
            self.ordres = None;
            c.commit();
            c.waitUntilCompleted();
            if let Some(e) = c.error() { eprintln!("Metal : {}", e.localizedDescription()); }
            Some(unsafe { std::slice::from_raw_parts(b.contents().as_ptr() as *const u8, n) }.to_vec())
        }).unwrap_or_else(|| vec![0; n])
    }

    fn taille(&mut self, l: u32, h: u32) {
        if self.dim == (l, h) || l == 0 || h == 0 { return; }
        if let Some((c, _)) = &self.couche { c.setDrawableSize(CGSize { width: l as f64, height: h as f64 }); self.dim = (l, h); }
    }

    fn montre(&mut self) -> bool {
        let ecran = self.ecran.take().flatten();
        autoreleasepool(|_| {
            let Some(c) = self.ordres.take() else { return true };
            // sur un écran à 120 images par seconde, une image sur deux : le mouvement reste régulier
            if let Some(e) = ecran { c.presentDrawable_afterMinimumDuration(ProtocolObject::from_ref(&*e), 1.0 / 75.0); }
            c.commit();
            if self.couche.is_some() { return true; }
            // sans fenêtre, rien ne freine : des dizaines d'images attendraient leur tour, et le Mac arrête ce qui attend trop longtemps
            c.waitUntilCompleted();
            c.error().inspect(|e| eprintln!("Metal : {}", e.localizedDescription())).is_none()
        })
    }
}
