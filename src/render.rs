//! Direct3D 11: satu segitiga layar penuh untuk latar, lalu satu persegi per lapisan.
use crate::{cfg::Prop, paket::{Lapis, Paket}, teks::{self, Huruf}, video::Video};
use std::{ffi::c_void, path::{Path, PathBuf}};
use windows::{core::*, Win32::{Foundation::*, Graphics::{Direct3D::*, Direct3D11::*, Dxgi::{Common::*, *}, Imaging::*},
    System::{Com::*, LibraryLoader::*}}};

#[repr(C)]
#[derive(Clone, Copy)]
struct Data {
    res: [f32; 2], t: f32, waktu: f32, asal: [f32; 2], tetikus: [f32; 2],
    warna: [[f32; 4]; 6], lengkung: [[f32; 4]; 2], gelombang: [f32; 4], warna_teks: [f32; 4],
    rona: [f32; 4], nada: [f32; 4], gain: [f32; 4], lift: [f32; 4], letak: [f32; 4], sumber: [f32; 4], suara: [f32; 4],
    fx: [[f32; 4]; 12], fxw: [[f32; 4]; 12], spektrum: [f32; 64],
}
#[repr(C)]
#[derive(Clone, Copy)]
struct DataLapis { kotak: [f32; 4], layar: [f32; 4], warna: [f32; 4], a: [f32; 4], b: [f32; 4], spektrum: [f32; 64] }
/// Keadaan yang berubah tiap frame.
#[derive(Clone, Copy)]
pub struct Momen { pub detik: f64, pub tetikus: [f32; 2], pub spektrum: [f32; 64] }
impl Default for Momen { fn default() -> Self { Momen { detik: 0., tetikus: [0.; 2], spektrum: [0.; 64] } } }

pub struct Gpu {
    pub dev: ID3D11Device, ctx: ID3D11DeviceContext, pabrik: IDXGIFactory2,
    vs: ID3D11VertexShader, cb: ID3D11Buffer, samp: ID3D11SamplerState, titik: ID3D11SamplerState,
    transisi: Option<(ID3D11PixelShader, ID3D11BlendState)>,
    /// Shader terakhir, supaya pratinjau editor tidak mengompilasi yang sama berulang kali.
    ingat: std::cell::RefCell<Option<(String, ID3D11PixelShader)>>,
    lapis: (ID3D11VertexShader, ID3D11PixelShader, ID3D11Buffer, ID3D11BlendState),
}
/// Gambar lapisan: tekstur, ukurannya, dan batas isi yang tidak transparan (kiri, kanan, bawah; 0..1).
struct FotoGpu { srv: ID3D11ShaderResourceView, ukuran: [f32; 2], batas: [f32; 4] }
/// Wallpaper yang sudah siap digambar.
pub struct Kertas {
    pub paket: Paket, pub prop: Prop, folder: PathBuf, ps: ID3D11PixelShader, gambar: Option<ID3D11ShaderResourceView>, ukuran: [f32; 2],
    foto: Vec<FotoGpu>, huruf: Huruf, pub video: Option<Video>,
}
#[derive(Default)]
pub struct TeksGpu(Vec<Option<(ID3D11ShaderResourceView, [f32; 4])>>);
pub struct Rantai { swap: IDXGISwapChain1, rtv: ID3D11RenderTargetView, pub w: i32, pub h: i32 }
/// Bagian dari kanvas virtual yang tampil di satu layar.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Bidang { pub asal: [f32; 2], pub res: [f32; 2] }

type D3DCompileFn = unsafe extern "system" fn(*const c_void, usize, PCSTR, *const c_void, *mut c_void, PCSTR, PCSTR, u32, u32,
    *mut *mut c_void, *mut *mut c_void) -> HRESULT;

/// Compiler hanya dimuat sebentar lalu dilepas, supaya tidak menetap di RAM.
fn kompilasi(sumber: &str, masuk: PCSTR, target: PCSTR) -> std::result::Result<Vec<u8>, String> {
    unsafe {
        let dll = LoadLibraryExW(w!("d3dcompiler_47.dll"), None, LOAD_LIBRARY_SEARCH_SYSTEM32).map_err(|e| e.message())?;
        let f: D3DCompileFn = std::mem::transmute(GetProcAddress(dll, s!("D3DCompile")).ok_or("D3DCompile tidak ada")?);
        let (mut kode, mut salah) = (std::ptr::null_mut(), std::ptr::null_mut());
        // 1 << 15 = D3DCOMPILE_OPTIMIZATION_LEVEL3
        let hr = f(sumber.as_ptr().cast(), sumber.len(), PCSTR::null(), std::ptr::null(), std::ptr::null_mut(), masuk, target, 1 << 15, 0, &mut kode, &mut salah);
        let ambil = |p: *mut c_void| (!p.is_null()).then(|| {
            let b = ID3DBlob::from_raw(p);
            std::slice::from_raw_parts(b.GetBufferPointer() as *const u8, b.GetBufferSize()).to_vec()
        });
        let (kode, salah) = (ambil(kode), ambil(salah));
        let _ = FreeLibrary(dll);
        if hr.is_err() { 
            // Buang nama file buatan compiler; yang berguna cuma nomor baris dan pesannya.
            let s = String::from_utf8_lossy(&salah.unwrap_or_default()).trim_end_matches('\0').lines().map(|b| match b.split_once("Shader@") {
                Some((_, b)) => format!("baris {}", b.split_once('(').map_or(b, |b| b.1).replacen("):", ":", 1)), None => b.into() }).collect::<Vec<_>>().join("\n");
            return Err(format!("shader error:\n{s}"));
        }
        kode.ok_or("shader kosong".into())
    }
}

impl Kertas {
    /// Lebar dibagi tinggi tiap lapisan gambar.
    pub fn rasio_foto(&self) -> Vec<f32> { self.foto.iter().map(|f| f.ukuran[0] / f.ukuran[1]).collect() }
    /// Tidak ada yang bergerak sendiri, jadi cukup digambar saat isinya berubah.
    pub fn diam(&self) -> bool {
        let (p, r) = (&self.paket, &self.prop);
        let polos = p.video.is_some() || p.shader.is_none() && (p.jenis() == "polos" || p.gelombang[0] == 0. || p.gelombang[2] == 0. || r.laju == 0.);
        polos && r.paralaks == 0. && !r.define.contains("FX_")
    }
}

impl Gpu {
    pub fn baru() -> Result<Gpu> {
        unsafe {
            let pabrik: IDXGIFactory6 = CreateDXGIFactory1()?;
            // GPU hemat daya (Intel di laptop), jadi NVIDIA bisa tetap tidur.
            let adapter: IDXGIAdapter1 = pabrik.EnumAdapterByGpuPreference(0, DXGI_GPU_PREFERENCE_MINIMUM_POWER)?;
            let (mut dev, mut ctx) = (None, None);
            D3D11CreateDevice(&adapter, D3D_DRIVER_TYPE_UNKNOWN, HMODULE::default(),
                D3D11_CREATE_DEVICE_BGRA_SUPPORT | D3D11_CREATE_DEVICE_VIDEO_SUPPORT,
                Some(&[D3D_FEATURE_LEVEL_11_0]), D3D11_SDK_VERSION, Some(&mut dev), None, Some(&mut ctx))?;
            let (dev, ctx) = (dev.unwrap(), ctx.unwrap());
            if let Ok(d) = dev.cast::<IDXGIDevice1>() { let _ = d.SetMaximumFrameLatency(1); }
            let kode = kompilasi(&format!("{}{}", include_str!("prelude.hlsl"), include_str!("gelombang.hlsl")), s!("vs"), s!("vs_5_0"))
                .map_err(|e| Error::new(E_FAIL, e))?;
            let (mut vs, mut cb, mut samp) = (None, None, None);
            dev.CreateVertexShader(&kode, None, Some(&mut vs))?;
            dev.CreateBuffer(&D3D11_BUFFER_DESC { ByteWidth: size_of::<Data>() as u32, Usage: D3D11_USAGE_DEFAULT,
                BindFlags: D3D11_BIND_CONSTANT_BUFFER.0 as u32, ..Default::default() }, None, Some(&mut cb))?;
            dev.CreateSamplerState(&D3D11_SAMPLER_DESC { Filter: D3D11_FILTER_MIN_MAG_MIP_LINEAR, AddressU: D3D11_TEXTURE_ADDRESS_CLAMP,
                AddressV: D3D11_TEXTURE_ADDRESS_CLAMP, AddressW: D3D11_TEXTURE_ADDRESS_CLAMP, MaxLOD: f32::MAX, ..Default::default() }, Some(&mut samp))?;
            let mut titik = None;
            dev.CreateSamplerState(&D3D11_SAMPLER_DESC { Filter: D3D11_FILTER_MIN_MAG_MIP_POINT, AddressU: D3D11_TEXTURE_ADDRESS_CLAMP,
                AddressV: D3D11_TEXTURE_ADDRESS_CLAMP, AddressW: D3D11_TEXTURE_ADDRESS_CLAMP, MaxLOD: f32::MAX, ..Default::default() }, Some(&mut titik))?;
            let sumber = include_str!("lapis.hlsl");
            let (kv, kp) = (kompilasi(sumber, s!("vs"), s!("vs_5_0")).map_err(|e| Error::new(E_FAIL, e))?, kompilasi(sumber, s!("ps"), s!("ps_5_0")).map_err(|e| Error::new(E_FAIL, e))?);
            let (mut lv, mut lp, mut lc, mut lb) = (None, None, None, None);
            dev.CreateVertexShader(&kv, None, Some(&mut lv))?;
            dev.CreatePixelShader(&kp, None, Some(&mut lp))?;
            dev.CreateBuffer(&D3D11_BUFFER_DESC { ByteWidth: size_of::<DataLapis>() as u32, Usage: D3D11_USAGE_DEFAULT,
                BindFlags: D3D11_BIND_CONSTANT_BUFFER.0 as u32, ..Default::default() }, None, Some(&mut lc))?;
            let mut d = D3D11_BLEND_DESC::default();
            d.RenderTarget[0] = D3D11_RENDER_TARGET_BLEND_DESC { BlendEnable: true.into(), SrcBlend: D3D11_BLEND_ONE, DestBlend: D3D11_BLEND_INV_SRC_ALPHA,
                BlendOp: D3D11_BLEND_OP_ADD, SrcBlendAlpha: D3D11_BLEND_ZERO, DestBlendAlpha: D3D11_BLEND_ONE, BlendOpAlpha: D3D11_BLEND_OP_ADD, RenderTargetWriteMask: 15 };
            dev.CreateBlendState(&d, Some(&mut lb))?;
            let lapis = (lv.unwrap(), lp.unwrap(), lc.unwrap(), lb.unwrap());
            Ok(Gpu { ingat: Default::default(), lapis, dev, ctx, pabrik: pabrik.cast()?, vs: vs.unwrap(), cb: cb.unwrap(), samp: samp.unwrap(), titik: titik.unwrap(), transisi: None })
        }
    }

    fn tekstur(&self, w: i32, h: i32, f: DXGI_FORMAT, langkah: i32, data: &[u8]) -> Result<ID3D11ShaderResourceView> {
        assert!(data.len() >= (langkah * h) as usize);
        unsafe {
            let (mut t, mut srv) = (None, None);
            self.dev.CreateTexture2D(&D3D11_TEXTURE2D_DESC { Width: w as u32, Height: h as u32, MipLevels: 1, ArraySize: 1, Format: f,
                SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 }, Usage: D3D11_USAGE_IMMUTABLE,
                BindFlags: D3D11_BIND_SHADER_RESOURCE.0 as u32, ..Default::default() },
                Some(&D3D11_SUBRESOURCE_DATA { pSysMem: data.as_ptr().cast(), SysMemPitch: langkah as u32, SysMemSlicePitch: 0 }), Some(&mut t))?;
            self.dev.CreateShaderResourceView(&t.unwrap(), None, Some(&mut srv))?;
            Ok(srv.unwrap())
        }
    }

    /// Gambar dikecilkan seperlunya untuk menutupi layar sebelum masuk GPU.
    fn muat_gambar(&self, file: &Path, w: i32, h: i32) -> Result<(ID3D11ShaderResourceView, [f32; 2])> {
        let (data, w, h) = baca_gambar(file, w, h, false)?;
        Ok((self.tekstur(w, h, DXGI_FORMAT_B8G8R8A8_UNORM, w * 4, &data)?, [w as f32, h as f32]))
    }

    /// Tepi transparannya dirapikan (premultiplied) sebelum dikecilkan, supaya tidak muncul garis gelap atau putih.
    fn muat_foto(&self, file: &Path, tinggi: i32) -> Result<FotoGpu> {
        let (data, w, h) = baca_gambar(file, 1, tinggi.max(1), true)?;
        let (mut kiri, mut kanan, mut bawah) = (w, 0, 0);
        for (i, _) in data.chunks_exact(4).enumerate().filter(|(_, p)| p[3] > 40) {
            let (x, y) = (i as i32 % w, i as i32 / w);
            (kiri, kanan, bawah) = (kiri.min(x), kanan.max(x + 1), bawah.max(y + 1));
        }
        if kanan == 0 { (kiri, kanan, bawah) = (0, w, h); }
        let batas = [kiri as f32 / w as f32, kanan as f32 / w as f32, bawah as f32 / h as f32, 0.];
        Ok(FotoGpu { srv: self.tekstur(w, h, DXGI_FORMAT_B8G8R8A8_UNORM, w * 4, &data)?, ukuran: [w as f32, h as f32], batas })
    }
    /// Latar pengganti untuk pratinjau video.
    pub fn pasang_latar(&self, k: &mut Kertas, data: &[u8], w: i32, h: i32) -> Result<()> {
        k.gambar = Some(self.tekstur(w, h, DXGI_FORMAT_B8G8R8A8_UNORM, w * 4, data)?);
        k.ukuran = [w as f32, h as f32];
        Ok(())
    }

    fn shader(&self, paket: &Paket, prop: &Prop) -> std::result::Result<ID3D11PixelShader, String> {
        let badan = match (&paket.shader, paket.jenis()) {
            (Some(s), _) => s.as_str(),
            (_, "gambar" | "video") => include_str!("gambar.hlsl"),
            (_, "polos") => include_str!("polos.hlsl"),
            _ if paket.bentuk.is_some() => include_str!("bentuk.hlsl"),
            _ => include_str!("gelombang.hlsl"),
        };
        let sumber = format!("{}{}\n#line 1\n{badan}", prop.define, include_str!("prelude.hlsl"));
        if let Some((s, ps)) = self.ingat.borrow().as_ref() { if *s == sumber { return Ok(ps.clone()); } }
        let kode = kompilasi(&sumber, s!("ps"), s!("ps_5_0"))?;
        let mut ps = None;
        unsafe { self.dev.CreatePixelShader(&kode, None, Some(&mut ps)) }.map_err(|e| e.message())?;
        let ps = ps.ok_or("shader kosong")?;
        *self.ingat.borrow_mut() = Some((sumber, ps.clone()));
        Ok(ps)
    }

    pub fn siapkan(&self, paket: &Paket, folder: &Path, prop: Prop, w: i32, h: i32) -> std::result::Result<Kertas, String> {
        let ps = self.shader(paket, &prop)?;
        let (gambar, ukuran) = match &paket.gambar {
            Some(g) => { let (a, b) = self.muat_gambar(&folder.join(g), w, h).map_err(|e| format!("gambar tidak bisa dibuka: {}", e.message()))?; (Some(a), b) }
            None if paket.bentuk.is_some() && paket.shader.is_none() && paket.jenis() == "gelombang" => {
                // Ukuran asli: kalau dikecilkan, data di alfanya ikut dikalikan ke warna.
                let (a, b) = self.muat_gambar(&folder.join(paket.bentuk.as_ref().unwrap()), i32::MAX, i32::MAX).map_err(|e| format!("bentuk tidak bisa dibuka: {}", e.message()))?;
                (Some(a), b)
            }
            None => (None, [w as f32, h as f32]),
        };
        let foto = paket.lapis.iter().filter_map(|l| match l { Lapis::Foto(f) => Some(f), _ => None })
            .map(|f| self.muat_foto(&folder.join(&f.file), (f.tinggi * h as f32).round() as i32).map_err(|e| format!("gambar {} tidak bisa dibuka: {}", f.file, e.message()))).collect::<std::result::Result<_, _>>()?;
        Ok(Kertas { foto, huruf: teks::muat_font(paket), paket: paket.clone(), prop, folder: folder.into(), ps, gambar, ukuran, video: None })
    }
    /// Video dibuka terpisah, karena thumbnail tidak membutuhkannya.
    pub fn buka_video(&self, k: &mut Kertas, utama: HWND, ulang: bool) -> std::result::Result<(), String> {
        if let Some(v) = &k.paket.video { k.video = Some(Video::buka(&self.dev, &k.folder.join(v), utama, ulang).map_err(|e| format!("video tidak bisa dibuka: {}", e.message()))?); }
        Ok(())
    }
    /// Shader hanya dikompilasi ulang kalau daftar efeknya berubah.
    pub fn atur_prop(&self, k: &mut Kertas, prop: Prop) {
        if prop.define != k.prop.define { if let Ok(ps) = self.shader(&k.paket, &prop) { k.ps = ps; } }
        k.prop = prop;
    }

    pub fn buat_teks(&self, k: &Kertas, isi: &[String], w: i32, h: i32) -> TeksGpu {
        if !k.prop.teks { return TeksGpu::default(); }
        TeksGpu(k.paket.teks().zip(&k.huruf).zip(isi).map(|((t, f), isi)| {
            let b = teks::gambar(t, f.as_ref()?, isi, w, h)?;
            Some((self.tekstur(b.w, b.h, DXGI_FORMAT_R8_UNORM, b.w, &b.data).ok()?, [b.x as f32, b.y as f32, b.w as f32, b.h as f32]))
        }).collect())
    }

    pub fn rantai(&self, hwnd: HWND, w: i32, h: i32) -> Result<Rantai> {
        unsafe {
            let swap = self.pabrik.CreateSwapChainForHwnd(&self.dev, hwnd, &DXGI_SWAP_CHAIN_DESC1 { Width: w as u32, Height: h as u32,
                Format: DXGI_FORMAT_B8G8R8A8_UNORM, SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
                BufferUsage: DXGI_USAGE_RENDER_TARGET_OUTPUT, BufferCount: 2, SwapEffect: DXGI_SWAP_EFFECT_FLIP_DISCARD,
                AlphaMode: DXGI_ALPHA_MODE_IGNORE, ..Default::default() }, None, None)?;
            let mut rtv = None;
            self.dev.CreateRenderTargetView(&swap.GetBuffer::<ID3D11Texture2D>(0)?, None, Some(&mut rtv))?;
            Ok(Rantai { swap, rtv: rtv.unwrap(), w, h })
        }
    }

    fn lukis(&self, rtv: &ID3D11RenderTargetView, w: i32, h: i32, b: Bidang, k: &Kertas, teks: &TeksGpu, m: &Momen) {
        let (p, r) = (&k.paket, &k.prop);
        let detik = m.detik * r.laju as f64;
        let rata = |a: usize, b: usize| m.spektrum[a..b].iter().sum::<f32>() / (b - a) as f32;
        let suara = [rata(0, 14), rata(14, 40), rata(40, 64), rata(0, 64)];
        let mut gelombang = p.gelombang;
        gelombang[0] *= 1. + suara[0] * r.reaktif * 3.;
        let (srv, ukuran) = match &k.video { Some(v) => (v.srv.clone(), [v.w as f32, v.h as f32]), None => (k.gambar.clone(), k.ukuran) };
        let d = Data { res: b.res, t: (detik * p.gelombang[2] as f64).rem_euclid(200. * std::f64::consts::PI) as f32, waktu: detik.rem_euclid(3600.) as f32,
            asal: b.asal, tetikus: m.tetikus, warna: p.warna, lengkung: p.lengkung, gelombang, warna_teks: r.warna_teks.unwrap_or(p.warna_teks),
            rona: r.rona, nada: r.nada, gain: r.gain, lift: r.lift, letak: [r.zoom * (1. + r.paralaks * 0.06), r.x, r.y, r.paralaks],
            sumber: [ukuran[0], ukuran[1], r.sejajar, r.balik as u32 as f32], suara, fx: r.fx, fxw: r.fxw, spektrum: m.spektrum };
        unsafe {
            let c = &self.ctx;
            c.UpdateSubresource(&self.cb, 0, None, (&d as *const Data).cast(), 0, 0);
            self.siap_lukis(rtv, w, h, &k.ps, if r.piksel { &self.titik } else { &self.samp }, &self.cb);
            c.PSSetShaderResources(0, Some(&[srv]));
            c.Draw(3, 0);
        }
        self.lukis_lapis(w, h, b, k, teks, m);
    }
    /// Menumpuk lapisan di atas latar, dari belakang ke depan.
    fn lukis_lapis(&self, w: i32, h: i32, b: Bidang, k: &Kertas, teks: &TeksGpu, m: &Momen) {
        if k.paket.lapis.is_empty() { return; }
        let c = &self.ctx;
        let (vs, ps, cb, bs) = &self.lapis;
        unsafe {
            c.IASetPrimitiveTopology(D3D_PRIMITIVE_TOPOLOGY_TRIANGLESTRIP);
            c.VSSetShader(vs, None);
            c.PSSetShader(ps, None);
            c.VSSetConstantBuffers(0, Some(&[Some(cb.clone())]));
            c.PSSetConstantBuffers(0, Some(&[Some(cb.clone())]));
            c.PSSetSamplers(0, Some(&[Some(self.samp.clone())]));
            c.OMSetBlendState(bs, None, u32::MAX);
        }
        let (mut it, mut ifo) = (0, 0);
        let kotak = |x: f32, y: f32, w: f32, h: f32| [x * b.res[0] - w / 2., y * b.res[1] - h / 2., w, h];
        let mut d = DataLapis { kotak: [0.; 4], layar: [w as f32, h as f32, b.asal[0], b.asal[1]], warna: [1.; 4], a: [0.; 4], b: [0.; 4], spektrum: m.spektrum };
        let warna = |w: [f32; 4], o: f32| [w[0], w[1], w[2], o];
        for l in &k.paket.lapis {
            let srv = match l {
                Lapis::Teks(t) => {
                    it += 1;
                    let Some(Some((srv, kt))) = teks.0.get(it - 1) else { continue };
                    (d.kotak, d.warna, d.a) = (*kt, warna(t.warna.or(k.prop.warna_teks).unwrap_or(k.paket.warna_teks), t.opasitas), [0.; 4]);
                    Some(srv.clone())
                }
                Lapis::Foto(f) => {
                    let g = &k.foto[ifo];
                    ifo += 1;
                    let tinggi = f.tinggi * b.res[1];
                    // Dibulatkan ke piksel penuh supaya tidak buram.
                    let kt = kotak(f.x, f.y, tinggi * g.ukuran[0] / g.ukuran[1], tinggi).map(f32::round);
                    (d.kotak, d.warna, d.a, d.b) = (kt, [1., 1., 1., f.opasitas], [1., f.balik as u32 as f32, f.bayangan, 0.], g.batas);
                    if f.balik { (d.b[0], d.b[1]) = (1. - g.batas[1], 1. - g.batas[0]); }
                    Some(g.srv.clone())
                }
                Lapis::Suara(s) => {
                    let tinggi = s.tinggi * b.res[1];
                    let lebar = if s.gaya == 3 { tinggi } else { s.lebar * b.res[0] };
                    (d.kotak, d.warna, d.a) = (kotak(s.x, s.y, lebar, tinggi), warna(s.warna, s.opasitas), [2., s.gaya as f32, s.jumlah, s.tebal]);
                    None
                }
            };
            unsafe {
                c.UpdateSubresource(cb, 0, None, (&d as *const DataLapis).cast(), 0, 0);
                c.PSSetShaderResources(0, Some(&[srv]));
                c.Draw(4, 0);
            }
        }
        unsafe { c.OMSetBlendState(None, None, u32::MAX); }
    }
    unsafe fn siap_lukis(&self, rtv: &ID3D11RenderTargetView, w: i32, h: i32, ps: &ID3D11PixelShader, samp: &ID3D11SamplerState, cb: &ID3D11Buffer) {
        let c = &self.ctx;
        c.OMSetRenderTargets(Some(&[Some(rtv.clone())]), None);
        c.RSSetViewports(Some(&[D3D11_VIEWPORT { Width: w as f32, Height: h as f32, MaxDepth: 1., ..Default::default() }]));
        c.IASetPrimitiveTopology(D3D_PRIMITIVE_TOPOLOGY_TRIANGLELIST);
        c.VSSetShader(&self.vs, None);
        c.PSSetShader(ps, None);
        c.PSSetConstantBuffers(0, Some(&[Some(cb.clone())]));
        c.PSSetSamplers(0, Some(&[Some(samp.clone())]));
    }

    /// `trans`: tekstur wallpaper lama, jenis transisi, dan kemajuannya 0..1.
    pub fn tampil(&mut self, r: &Rantai, b: Bidang, k: &Kertas, teks: &TeksGpu, m: &Momen, trans: Option<(&ID3D11ShaderResourceView, u32, f32)>) -> Result<()> {
        self.lukis(&r.rtv, r.w, r.h, b, k, teks, m);
        if let Some((lama, jenis, maju)) = trans { self.lukis_transisi(r, lama, jenis, maju)?; }
        unsafe { r.swap.Present(0, DXGI_PRESENT(0)).ok() }
    }
    fn lukis_transisi(&mut self, r: &Rantai, lama: &ID3D11ShaderResourceView, jenis: u32, maju: f32) -> Result<()> {
        unsafe {
            if self.transisi.is_none() {
                let kode = kompilasi(include_str!("transisi.hlsl"), s!("ps"), s!("ps_5_0")).map_err(|e| Error::new(E_FAIL, e))?;
                let (mut ps, mut bs) = (None, None);
                self.dev.CreatePixelShader(&kode, None, Some(&mut ps))?;
                let mut d = D3D11_BLEND_DESC::default();
                d.RenderTarget[0] = D3D11_RENDER_TARGET_BLEND_DESC { BlendEnable: true.into(), SrcBlend: D3D11_BLEND_SRC_ALPHA, DestBlend: D3D11_BLEND_INV_SRC_ALPHA,
                    BlendOp: D3D11_BLEND_OP_ADD, SrcBlendAlpha: D3D11_BLEND_ZERO, DestBlendAlpha: D3D11_BLEND_ONE, BlendOpAlpha: D3D11_BLEND_OP_ADD, RenderTargetWriteMask: 15 };
                self.dev.CreateBlendState(&d, Some(&mut bs))?;
                self.transisi = Some((ps.unwrap(), bs.unwrap()));
            }
            let (ps, bs) = self.transisi.as_ref().unwrap();
            // Memakai buffer yang sama; hanya 16 byte pertama yang dibaca shader ini.
            let mut d = [0f32; size_of::<Data>() / 4];
            d[..4].copy_from_slice(&[maju, jenis as f32, r.w as f32, r.h as f32]);
            self.ctx.UpdateSubresource(&self.cb, 0, None, d.as_ptr().cast(), 0, 0);
            self.siap_lukis(&r.rtv, r.w, r.h, ps, &self.samp, &self.cb);
            self.ctx.PSSetShaderResources(0, Some(&[Some(lama.clone())]));
            self.ctx.OMSetBlendState(bs, None, u32::MAX);
            self.ctx.Draw(3, 0);
            self.ctx.OMSetBlendState(None, None, u32::MAX);
        }
        Ok(())
    }

    /// Render sekali ke tekstur, dipakai untuk transisi dan tangkapan.
    pub fn beku(&self, k: &Kertas, teks: &TeksGpu, b: Bidang, w: i32, h: i32, m: &Momen) -> Result<(ID3D11Texture2D, ID3D11ShaderResourceView)> {
        unsafe {
            let (mut a, mut rtv, mut srv) = (None, None, None);
            self.dev.CreateTexture2D(&D3D11_TEXTURE2D_DESC { Width: w as u32, Height: h as u32, MipLevels: 1, ArraySize: 1, Format: DXGI_FORMAT_B8G8R8A8_UNORM,
                SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 }, BindFlags: (D3D11_BIND_RENDER_TARGET | D3D11_BIND_SHADER_RESOURCE).0 as u32, ..Default::default() }, None, Some(&mut a))?;
            let a = a.unwrap();
            self.dev.CreateRenderTargetView(&a, None, Some(&mut rtv))?;
            self.dev.CreateShaderResourceView(&a, None, Some(&mut srv))?;
            self.lukis(&rtv.unwrap(), w, h, b, k, teks, m);
            Ok((a, srv.unwrap()))
        }
    }
    /// Render sekali ke memori (BGRA).
    pub fn foto(&self, k: &Kertas, isi: &[String], w: i32, h: i32, m: &Momen) -> Result<Vec<u8>> {
        unsafe {
            let (a, _) = self.beku(k, &self.buat_teks(k, isi, w, h), Bidang { asal: [0.; 2], res: [w as f32, h as f32] }, w, h, m)?;
            let mut b = None;
            self.dev.CreateTexture2D(&D3D11_TEXTURE2D_DESC { Width: w as u32, Height: h as u32, MipLevels: 1, ArraySize: 1, Format: DXGI_FORMAT_B8G8R8A8_UNORM,
                SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 }, Usage: D3D11_USAGE_STAGING, CPUAccessFlags: D3D11_CPU_ACCESS_READ.0 as u32, ..Default::default() }, None, Some(&mut b))?;
            let b = b.unwrap();
            self.ctx.CopyResource(&b, &a);
            let mut m = D3D11_MAPPED_SUBRESOURCE::default();
            self.ctx.Map(&b, 0, D3D11_MAP_READ, 0, Some(&mut m))?;
            let hasil = (0..h as usize).flat_map(|y| std::slice::from_raw_parts((m.pData as *const u8).add(y * m.RowPitch as usize), w as usize * 4)).copied().collect();
            self.ctx.Unmap(&b, 0);
            Ok(hasil)
        }
    }
}

fn wic() -> Result<IWICImagingFactory> { unsafe { CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER) } }

/// Asal gambar: file, atau yang tertanam di exe.
/// `alfa`: hasilnya premultiplied.
fn baca_gambar(file: &Path, w: i32, h: i32, alfa: bool) -> Result<(Vec<u8>, i32, i32)> {
    unsafe {
        let wic = wic()?;
        let buka = wic.CreateDecoderFromFilename(&HSTRING::from(file), None, GENERIC_READ, WICDecodeMetadataCacheOnDemand)?;
        let bingkai = buka.GetFrame(0)?;
        let (mut iw, mut ih) = (0, 0);
        bingkai.GetSize(&mut iw, &mut ih)?;
        let s = (w as f64 / iw as f64).max(h as f64 / ih as f64).min(1.).min(8192. / iw.max(ih) as f64);
        let (w, h) = (((iw as f64 * s).round() as i32).max(1), ((ih as f64 * s).round() as i32).max(1));
        let (skala, ubah) = (wic.CreateBitmapScaler()?, wic.CreateFormatConverter()?);
        let ubah_ke = |dari: &IWICBitmapSource, f| ubah.Initialize(dari, f, WICBitmapDitherTypeNone, None, 0., WICBitmapPaletteTypeCustom);
        // Alfa di gambar bentuk ombak adalah data, bukan transparansi, jadi untuk latar tidak boleh dikalikan ke warnanya.
        let hasil: IWICBitmapSource = if alfa {
            ubah_ke(&bingkai.cast()?, &GUID_WICPixelFormat32bppPBGRA)?;
            skala.Initialize(&ubah, w as u32, h as u32, WICBitmapInterpolationModeFant)?;
            skala.cast()?
        } else {
            skala.Initialize(&bingkai, w as u32, h as u32, WICBitmapInterpolationModeFant)?;
            ubah_ke(&skala.cast()?, &GUID_WICPixelFormat32bppBGRA)?;
            ubah.cast()?
        };
        let mut data = vec![0u8; (w * h * 4) as usize];
        hasil.CopyPixels(std::ptr::null(), (w * 4) as u32, &mut data)?;
        Ok((data, w, h))
    }
}
/// Perkecil file gambar menjadi thumbnail JPEG.
pub fn kecilkan(file: &Path, ke: &Path, w: i32, h: i32) -> Result<()> { let (d, w, h) = baca_gambar(file, w, h, false)?; simpan_gambar(ke, &d, w, h) }

/// Simpan piksel BGRA sebagai PNG atau JPEG, tergantung ekstensi.
pub fn simpan_gambar(file: &Path, data: &[u8], w: i32, h: i32) -> Result<()> {
    unsafe {
        let wic = wic()?;
        let s = wic.CreateStream()?;
        s.InitializeFromFilename(&HSTRING::from(file), GENERIC_WRITE.0)?;
        let png = file.extension().is_some_and(|e| e == "png");
        let e = wic.CreateEncoder(if png { &GUID_ContainerFormatPng } else { &GUID_ContainerFormatJpeg }, std::ptr::null())?;
        e.Initialize(&s, WICBitmapEncoderNoCache)?;
        let mut f = None;
        e.CreateNewFrame(&mut f, std::ptr::null_mut())?;
        let f = f.unwrap();
        f.Initialize(None)?;
        f.SetSize(w as u32, h as u32)?;
        let b = wic.CreateBitmapFromMemory(w as u32, h as u32, &GUID_WICPixelFormat32bppBGR, (w * 4) as u32, data)?;
        f.SetPixelFormat(&mut GUID_WICPixelFormat24bppBGR.clone())?;
        let c = wic.CreateFormatConverter()?;
        c.Initialize(&b, &GUID_WICPixelFormat24bppBGR, WICBitmapDitherTypeNone, None, 0., WICBitmapPaletteTypeCustom)?;
        f.WriteSource(&c, std::ptr::null())?;
        f.Commit()?;
        e.Commit()
    }
}

#[cfg(test)]
mod tes {
    use super::*;
    #[test]
    fn alfa_latar_tidak_dikalikan() {
        // PNG 2x1 RGBA: (200, 100, 50, 0) dan (200, 100, 50, 128).
        let png = [137u8, 80, 78, 71, 13, 10, 26, 10, 0, 0, 0, 13, 73, 72, 68, 82, 0, 0, 0, 2, 0, 0, 0, 1, 8, 6, 0, 0, 0, 244, 34, 127, 138, 0, 0, 0, 15, 73, 68, 65, 84, 120, 156, 99, 56, 145, 98, 196, 0, 196, 13, 0, 15, 97, 3, 61, 87, 76, 57, 2, 0, 0, 0, 0, 73, 69, 78, 68, 174, 66, 96, 130];
        let f = std::env::temp_dir().join(format!("studio-alfa-{}.png", std::process::id()));
        std::fs::write(&f, png).unwrap();
        unsafe { let _ = CoInitializeEx(None, COINIT_MULTITHREADED); }
        let (a, b) = (baca_gambar(&f, 2, 1, false).unwrap().0, baca_gambar(&f, 2, 1, true).unwrap().0);
        let _ = std::fs::remove_file(&f);
        assert_eq!(a, [50, 100, 200, 0, 50, 100, 200, 128]);
        assert!(b[..4] == [0; 4] && b[7] == 128 && b[6].abs_diff(100) < 2);
    }
    #[test]
    fn semua_shader_terkompilasi() {
        kompilasi(include_str!("transisi.hlsl"), s!("ps"), s!("ps_5_0")).unwrap();
        kompilasi(include_str!("lapis.hlsl"), s!("vs"), s!("vs_5_0")).unwrap();
        kompilasi(include_str!("lapis.hlsl"), s!("ps"), s!("ps_5_0")).unwrap();
        let semua: String = crate::cfg::FX.iter().map(|f| format!("#define FX_{} 1\n", f.to_uppercase())).collect();
        for badan in [include_str!("bentuk.hlsl"), include_str!("gelombang.hlsl"), include_str!("gambar.hlsl"), include_str!("polos.hlsl")] {
            kompilasi(&format!("{semua}#define NADA 1\n{}\n{badan}", include_str!("prelude.hlsl")), s!("ps"), s!("ps_5_0")).unwrap();
        }
    }
}
