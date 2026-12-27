//! Direct3D 11. Marche sur toutes les cartes depuis 2010, et sans carte grâce à WARP.
use super::gpu::*;
use windows::Win32::Foundation::{HMODULE, HWND};
use windows::Win32::Graphics::Direct3D::Fxc::{D3DCOMPILE_OPTIMIZATION_LEVEL3, D3DCompile};
use windows::Win32::Graphics::Direct3D::*;
use windows::Win32::Graphics::Direct3D11::*;
use windows::Win32::Graphics::Dxgi::Common::*;
use windows::Win32::Graphics::Dxgi::*;
use windows::core::{Interface, PCSTR, Result, s};

const ENTETE: &str = r#"
#define vec2 float2
#define vec3 float3
#define vec4 float4
#define mix lerp
#define fract frac
#define arctan atan2
cbuffer B : register(b0) { float4 u[64]; };
Texture2D t0 : register(t0); Texture2D t1 : register(t1); Texture2D t2 : register(t2); Texture2D t3 : register(t3); Texture2D t4 : register(t4);
SamplerState sc : register(s0); SamplerState sr : register(s1);
#define tex0(p, l) t0.SampleLevel(sc, p, l)
#define tex1(p, l) t1.SampleLevel(sc, p, l)
#define tex2(p, l) t2.SampleLevel(sr, p, l)
#define tex3(p, l) t3.SampleLevel(sc, p, l)
#define tex4(p, l) t4.SampleLevel(sc, p, l)
"#;

const PIED: &str = r#"
struct V { float4 pos : SV_Position; float2 p : TEXCOORD0; float2 q : TEXCOORD1; nointerpolation float4 r : TEXCOORD2; nointerpolation float4 a : TEXCOORD3; nointerpolation float4 b : TEXCOORD4; nointerpolation float4 c : TEXCOORD5; nointerpolation float4 d : TEXCOORD6; };
V vs_plein(uint i : SV_VertexID) { V v = (V)0; v.p = float2((i << 1) & 2, i & 2); v.q = v.p * 2.0 - 1.0; v.pos = float4(v.p.x * 2.0 - 1.0, 1.0 - v.p.y * 2.0, 0.0, 1.0); return v; }
V vs_formes(uint i : SV_VertexID, float4 r : A0, float4 a : A1, float4 b : A2, float4 c : A3, float4 d : A4) {
    V v; float2 k = float2((i == 1 || i == 2 || i == 4) ? 1.0 : -1.0, (i == 2 || i == 4 || i == 5) ? 1.0 : -1.0);
    float2 l = k * r.zw; float co = cos(a.x), si = sin(a.x);
    v.p = (r.xy + float2(l.x * co - l.y * si, l.x * si + l.y * co)) / u[0].xy; v.q = k; v.r = r; v.a = a; v.b = b; v.c = c; v.d = d;
    v.pos = float4(v.p.x * 2.0 - 1.0, 1.0 - v.p.y * 2.0, 0.0, 1.0); return v;
}
float4 ps(V v) : SV_Target { return peint(v.p, v.q, v.r, v.a, v.b, v.c, v.d); }
"#;

struct Texture { tex: ID3D11Texture2D, vue: ID3D11ShaderResourceView, cible: Option<ID3D11RenderTargetView>, l: u32, h: u32, f: Format }

pub struct D3d11 {
    dev: ID3D11Device,
    ctx: ID3D11DeviceContext,
    chaine: Option<IDXGISwapChain1>,
    /// La carte graphique a disparu, et la chaîne avec elle.
    perdue: bool,
    ecran: Option<ID3D11RenderTargetView>,
    dim: (u32, u32),
    textures: Vec<Option<Texture>>,
    progs: Vec<ID3D11PixelShader>,
    plein: ID3D11VertexShader,
    formes: ID3D11VertexShader,
    plan: ID3D11InputLayout,
    constantes: ID3D11Buffer,
    sommets: ID3D11Buffer,
    peint: ID3D11BlendState,
}

fn compile(source: &str, entree: PCSTR, modele: PCSTR) -> Result<ID3DBlob> {
    let (mut code, mut erreurs) = (None, None);
    let r = unsafe { D3DCompile(source.as_ptr() as _, source.len(), None, None, None, entree, modele, D3DCOMPILE_OPTIMIZATION_LEVEL3, 0, &mut code, Some(&mut erreurs)) };
    if let (Err(_), Some(e)) = (&r, &erreurs) { eprintln!("{}", String::from_utf8_lossy(octets(e))); }
    r.map(|_| code.unwrap())
}
fn octets(b: &ID3DBlob) -> &[u8] { unsafe { std::slice::from_raw_parts(b.GetBufferPointer() as *const u8, b.GetBufferSize()) } }

const FORMES: usize = 4096;

impl D3d11 {
    /// Sans fenêtre, on ne dessine que dans des textures.
    pub fn nouveau(fenetre: Option<HWND>) -> Result<D3d11> {
        unsafe {
            let (mut dev, mut ctx) = (None, None);
            for t in [D3D_DRIVER_TYPE_HARDWARE, D3D_DRIVER_TYPE_WARP] {
                if D3D11CreateDevice(None, t, HMODULE::default(), D3D11_CREATE_DEVICE_BGRA_SUPPORT, Some(&[D3D_FEATURE_LEVEL_11_0]), D3D11_SDK_VERSION, Some(&mut dev), None, Some(&mut ctx)).is_ok() { break; }
            }
            let (Some(dev), Some(ctx)) = (dev, ctx) else { return Err(windows::core::Error::from_hresult(DXGI_ERROR_UNSUPPORTED)) };
            let source = format!("{ENTETE}{COMMUN}vec4 peint(vec2 p, vec2 q, vec4 r, vec4 a, vec4 b, vec4 c, vec4 d) {{ return b; }}{PIED}");
            let (vp, vf) = (compile(&source, s!("vs_plein"), s!("vs_5_0"))?, compile(&source, s!("vs_formes"), s!("vs_5_0"))?);
            let (mut plein, mut formes, mut plan) = (None, None, None);
            dev.CreateVertexShader(octets(&vp), None, Some(&mut plein))?;
            dev.CreateVertexShader(octets(&vf), None, Some(&mut formes))?;
            let e: [D3D11_INPUT_ELEMENT_DESC; 5] = std::array::from_fn(|i| D3D11_INPUT_ELEMENT_DESC {
                SemanticName: s!("A"), SemanticIndex: i as u32, Format: DXGI_FORMAT_R32G32B32A32_FLOAT, InputSlot: 0, AlignedByteOffset: i as u32 * 16, InputSlotClass: D3D11_INPUT_PER_INSTANCE_DATA, InstanceDataStepRate: 1,
            });
            dev.CreateInputLayout(&e, octets(&vf), Some(&mut plan))?;
            let tampon = |taille: usize, usage: D3D11_BIND_FLAG| -> Result<ID3D11Buffer> {
                let mut b = None;
                dev.CreateBuffer(&D3D11_BUFFER_DESC { ByteWidth: taille as u32, Usage: D3D11_USAGE_DYNAMIC, BindFlags: usage.0 as u32, CPUAccessFlags: D3D11_CPU_ACCESS_WRITE.0 as u32, ..Default::default() }, None, Some(&mut b))?;
                Ok(b.unwrap())
            };
            let (constantes, sommets) = (tampon(size_of::<Uniformes>(), D3D11_BIND_CONSTANT_BUFFER)?, tampon(FORMES * size_of::<Forme>(), D3D11_BIND_VERTEX_BUFFER)?);
            let mut bords = [None, None];
            for (k, mode) in [D3D11_TEXTURE_ADDRESS_CLAMP, D3D11_TEXTURE_ADDRESS_WRAP].into_iter().enumerate() {
                dev.CreateSamplerState(&D3D11_SAMPLER_DESC { Filter: D3D11_FILTER_MIN_MAG_MIP_LINEAR, AddressU: mode, AddressV: mode, AddressW: mode, MaxLOD: 32.0, ComparisonFunc: D3D11_COMPARISON_NEVER, MaxAnisotropy: 1, ..Default::default() }, Some(&mut bords[k]))?;
            }
            let mut d = D3D11_BLEND_DESC::default();
            d.RenderTarget[0] = D3D11_RENDER_TARGET_BLEND_DESC {
                BlendEnable: true.into(), SrcBlend: D3D11_BLEND_ONE, DestBlend: D3D11_BLEND_INV_SRC_ALPHA, BlendOp: D3D11_BLEND_OP_ADD, SrcBlendAlpha: D3D11_BLEND_ONE, DestBlendAlpha: D3D11_BLEND_INV_SRC_ALPHA, BlendOpAlpha: D3D11_BLEND_OP_ADD,
                RenderTargetWriteMask: D3D11_COLOR_WRITE_ENABLE_ALL.0 as u8,
            };
            let mut peint = None;
            dev.CreateBlendState(&d, Some(&mut peint))?;
            let mut rast = None;
            dev.CreateRasterizerState(&D3D11_RASTERIZER_DESC { FillMode: D3D11_FILL_SOLID, CullMode: D3D11_CULL_NONE, DepthClipEnable: true.into(), ..Default::default() }, Some(&mut rast))?;
            ctx.RSSetState(rast.as_ref());
            ctx.IASetPrimitiveTopology(D3D_PRIMITIVE_TOPOLOGY_TRIANGLELIST);
            ctx.PSSetSamplers(0, Some(&bords));
            ctx.PSSetConstantBuffers(0, Some(&[Some(constantes.clone())]));
            ctx.VSSetConstantBuffers(0, Some(&[Some(constantes.clone())]));
            let mut g = D3d11 { dev, ctx, chaine: None, perdue: false, ecran: None, dim: (0, 0), textures: Vec::new(), progs: Vec::new(), plein: plein.unwrap(), formes: formes.unwrap(), plan: plan.unwrap(), constantes, sommets, peint: peint.unwrap() };
            if let Some(f) = fenetre {
                let dxgi: IDXGIDevice1 = g.dev.cast()?;
                let _ = dxgi.SetMaximumFrameLatency(1);
                let usine: IDXGIFactory2 = dxgi.GetAdapter()?.GetParent()?;
                let d = DXGI_SWAP_CHAIN_DESC1 {
                    Width: 0, Height: 0, Format: DXGI_FORMAT_R8G8B8A8_UNORM, SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 }, BufferUsage: DXGI_USAGE_RENDER_TARGET_OUTPUT, BufferCount: 2,
                    Scaling: DXGI_SCALING_STRETCH, SwapEffect: DXGI_SWAP_EFFECT_FLIP_DISCARD, ..Default::default()
                };
                g.chaine = Some(usine.CreateSwapChainForHwnd(&g.dev, f, &d, None, None)?);
                let _ = usine.MakeWindowAssociation(f, DXGI_MWA_NO_ALT_ENTER);
            }
            Ok(g)
        }
    }

    /// Windows n'accepte qu'une chaîne d'images par fenêtre : l'ancienne part avant qu'on en refasse une.
    fn lache(&mut self) {
        (self.ecran, self.chaine, self.perdue) = (None, None, true);
        unsafe { self.ctx.ClearState(); self.ctx.Flush(); }
    }

    fn remplit<T>(&self, b: &ID3D11Buffer, d: &[T]) {
        unsafe {
            let mut m = D3D11_MAPPED_SUBRESOURCE::default();
            if self.ctx.Map(b, 0, D3D11_MAP_WRITE_DISCARD, 0, Some(&mut m)).is_ok() {
                std::ptr::copy_nonoverlapping(d.as_ptr() as *const u8, m.pData as *mut u8, size_of_val(d));
                self.ctx.Unmap(b, 0);
            }
        }
    }
}

fn dxgi(f: Format) -> (DXGI_FORMAT, u32) {
    match f { Format::Rgba8 => (DXGI_FORMAT_R8G8B8A8_UNORM, 4), Format::R8 => (DXGI_FORMAT_R8_UNORM, 1), Format::Rgba16f => (DXGI_FORMAT_R16G16B16A16_FLOAT, 8) }
}

impl Gpu for D3d11 {
    fn texture(&mut self, l: u32, h: u32, f: Format, cible: bool, _repete: bool, image: Option<&[u8]>) -> Tex {
        let (l, h) = (l.max(1), h.max(1));
        let mips = !cible && f == Format::Rgba8;
        let lien = D3D11_BIND_SHADER_RESOURCE.0 | if cible || mips { D3D11_BIND_RENDER_TARGET.0 } else { 0 };
        let desc = D3D11_TEXTURE2D_DESC {
            Width: l, Height: h, MipLevels: if mips { 0 } else { 1 }, ArraySize: 1, Format: dxgi(f).0, SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 }, Usage: D3D11_USAGE_DEFAULT, BindFlags: lien as u32,
            MiscFlags: if mips { D3D11_RESOURCE_MISC_GENERATE_MIPS.0 as u32 } else { 0 }, ..Default::default()
        };
        unsafe {
            let (mut tex, mut vue, mut rtv) = (None, None, None);
            // une carte qui vient de disparaître refuse tout : `montre` le dira
            if self.dev.CreateTexture2D(&desc, None, Some(&mut tex)).is_ok() && let Some(tex) = tex {
                let _ = self.dev.CreateShaderResourceView(&tex, None, Some(&mut vue));
                if cible { let _ = self.dev.CreateRenderTargetView(&tex, None, Some(&mut rtv)); }
                if let Some(vue) = vue {
                    self.textures.push(Some(Texture { tex, vue, cible: rtv, l, h, f }));
                    let t = self.textures.len() - 1;
                    if let Some(i) = image { self.ecrit(t, 0, 0, l, h, i); }
                    return t;
                }
            }
            self.textures.push(None);
            self.textures.len() - 1
        }
    }

    fn ecrit(&mut self, t: Tex, x: u32, y: u32, l: u32, h: u32, image: &[u8]) {
        let Some(t) = &self.textures[t] else { return };
        let o = dxgi(t.f).1;
        assert!(image.len() >= (l * h * o) as usize && x + l <= t.l && y + h <= t.h);
        let b = D3D11_BOX { left: x, top: y, front: 0, right: x + l, bottom: y + h, back: 1 };
        unsafe {
            self.ctx.UpdateSubresource(&t.tex, 0, Some(&b), image.as_ptr() as _, l * o, 0);
            if t.cible.is_none() && t.f == Format::Rgba8 { self.ctx.GenerateMips(&t.vue); }
        }
    }

    fn jette(&mut self, t: Tex) { self.textures[t] = None; }

    fn programme(&mut self, source: &str) -> Prog {
        let code = compile(&format!("{ENTETE}{COMMUN}{source}{PIED}"), s!("ps"), s!("ps_5_0")).expect("nuanceur");
        let mut p = None;
        unsafe { let _ = self.dev.CreatePixelShader(octets(&code), None, Some(&mut p)); }
        self.progs.push(p.expect("nuanceur"));
        self.progs.len() - 1
    }

    fn dessine(&mut self, cible: Option<Tex>, p: Prog, textures: &[Tex], u: &Uniformes, formes: Option<&[Forme]>, peint: bool) {
        let (rtv, l, h) = match cible {
            Some(t) => match &self.textures[t] { Some(t) => (t.cible.clone(), t.l, t.h), None => return },
            None => (self.ecran.clone(), self.dim.0, self.dim.1),
        };
        if rtv.is_none() { return; }
        self.remplit(&self.constantes, u);
        unsafe {
            let c = &self.ctx;
            // une texture ne peut pas être lue et peinte en même temps : on la détache d'abord
            c.PSSetShaderResources(0, Some(&[const { None }; 5]));
            c.OMSetRenderTargets(Some(&[rtv]), None);
            let vues: Vec<Option<ID3D11ShaderResourceView>> = textures.iter().map(|&t| self.textures[t].as_ref().map(|t| t.vue.clone())).collect();
            c.PSSetShaderResources(0, Some(&vues));
            c.RSSetViewports(Some(&[D3D11_VIEWPORT { Width: l as f32, Height: h as f32, MaxDepth: 1.0, ..Default::default() }]));
            c.OMSetBlendState(if peint { Some(&self.peint) } else { None }, None, u32::MAX);
            c.PSSetShader(&self.progs[p], None);
            match formes {
                None => { c.IASetInputLayout(None); c.VSSetShader(&self.plein, None); c.Draw(3, 0); }
                Some(f) => {
                    c.IASetInputLayout(&self.plan);
                    c.VSSetShader(&self.formes, None);
                    c.IASetVertexBuffers(0, 1, Some(&Some(self.sommets.clone())), Some(&(size_of::<Forme>() as u32)), Some(&0));
                    for f in f.chunks(FORMES) { self.remplit(&self.sommets, f); c.DrawInstanced(6, f.len() as u32, 0, 0); }
                }
            }
        }
    }

    fn lit(&mut self, t: Tex) -> Vec<u8> {
        let Some(t) = &self.textures[t] else { return Vec::new() };
        let o = dxgi(t.f).1;
        let mut r = vec![0; (t.l * t.h * o) as usize];
        unsafe {
            let desc = D3D11_TEXTURE2D_DESC { Width: t.l, Height: t.h, MipLevels: 1, ArraySize: 1, Format: dxgi(t.f).0, SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 }, Usage: D3D11_USAGE_STAGING, CPUAccessFlags: D3D11_CPU_ACCESS_READ.0 as u32, ..Default::default() };
            let (mut copie, mut m) = (None, D3D11_MAPPED_SUBRESOURCE::default());
            if self.dev.CreateTexture2D(&desc, None, Some(&mut copie)).is_err() { return r; }
            let copie = copie.unwrap();
            self.ctx.CopyResource(&copie, &t.tex);
            if self.ctx.Map(&copie, 0, D3D11_MAP_READ, 0, Some(&mut m)).is_ok() {
                let ligne = (t.l * o) as usize;
                for y in 0..t.h as usize { std::ptr::copy_nonoverlapping((m.pData as *const u8).add(y * m.RowPitch as usize), r.as_mut_ptr().add(y * ligne), ligne); }
                self.ctx.Unmap(&copie, 0);
            }
        }
        r
    }

    fn taille(&mut self, l: u32, h: u32) {
        let Some(c) = &self.chaine else { return };
        if self.dim == (l, h) || l == 0 || h == 0 { return; }
        unsafe {
            self.ecran = None;
            self.ctx.OMSetRenderTargets(None, None);
            if c.ResizeBuffers(0, l, h, DXGI_FORMAT_UNKNOWN, DXGI_SWAP_CHAIN_FLAG(0)).is_ok() && let Ok(b) = c.GetBuffer::<ID3D11Texture2D>(0) {
                let _ = self.dev.CreateRenderTargetView(&b, None, Some(&mut self.ecran));
                self.dim = (l, h);
            }
        }
    }

    fn montre(&mut self) -> bool {
        let Some(c) = &self.chaine else { return !self.perdue };
        let r = unsafe { c.Present(1, DXGI_PRESENT(0)) };
        if r == DXGI_ERROR_DEVICE_REMOVED || r == DXGI_ERROR_DEVICE_RESET { self.lache(); }
        !self.perdue
    }
}

#[test]
fn une_chaine_par_fenetre() {
    use windows::Win32::UI::WindowsAndMessaging::*;
    use windows::core::w;
    unsafe {
        let f = CreateWindowExW(WINDOW_EX_STYLE(0), w!("STATIC"), w!(""), WS_POPUP, 0, 0, 64, 64, None, None, None, None).unwrap();
        let mut g = D3d11::nouveau(Some(f)).unwrap();
        g.taille(64, 64);
        assert!(g.montre());
        assert!(D3d11::nouveau(Some(f)).is_err());
        g.lache();
        assert!(!g.montre());
        assert!(D3d11::nouveau(Some(f)).is_ok());
        let _ = DestroyWindow(f);
    }
}
