//! Direct3D 11: satu segitiga layar penuh per frame.
use crate::{cfg::Prop, paket::Paket, teks::{self, Huruf}, video::Video};
use std::{ffi::c_void, path::{Path, PathBuf}};
use windows::{core::*, Win32::{Foundation::*, Graphics::{Direct3D::*, Direct3D11::*, Dxgi::{Common::*, *}, Imaging::*},
    System::{Com::*, LibraryLoader::*}}};

#[repr(C)]
#[derive(Clone, Copy)]
struct Data {
    res: [f32; 2], t: f32, waktu: f32, asal: [f32; 2], tetikus: [f32; 2],
    warna: [[f32; 4]; 6], lengkung: [[f32; 4]; 2], gelombang: [f32; 4], kotak: [f32; 4], warna_teks: [f32; 4],
    rona: [f32; 4], nada: [f32; 4], gain: [f32; 4], lift: [f32; 4], letak: [f32; 4], sumber: [f32; 4], suara: [f32; 4],
    fx: [[f32; 4]; 12], fxw: [[f32; 4]; 12], spektrum: [f32; 64],
}
/// Keadaan yang berubah tiap frame.
#[derive(Clone, Copy)]
pub struct Momen { pub detik: f64, pub tetikus: [f32; 2], pub spektrum: [f32; 64] }
impl Default for Momen { fn default() -> Self { Momen { detik: 0., tetikus: [0.; 2], spektrum: [0.; 64] } } }

pub struct Gpu {
    pub dev: ID3D11Device, ctx: ID3D11DeviceContext, pabrik: IDXGIFactory2,
    vs: ID3D11VertexShader, cb: ID3D11Buffer, samp: ID3D11SamplerState, titik: ID3D11SamplerState,
    transisi: Option<(ID3D11PixelShader, ID3D11BlendState)>,
}
/// Wallpaper yang sudah siap digambar.
pub struct Kertas {
    pub paket: Paket, pub prop: Prop, folder: PathBuf, ps: ID3D11PixelShader, gambar: Option<ID3D11ShaderResourceView>, ukuran: [f32; 2],
    huruf: Huruf, pub video: Option<Video>,
}
#[derive(Default)]
pub struct TeksGpu { srv: Option<ID3D11ShaderResourceView>, kotak: [f32; 4] }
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
            Ok(Gpu { dev, ctx, pabrik: pabrik.cast()?, vs: vs.unwrap(), cb: cb.unwrap(), samp: samp.unwrap(), titik: titik.unwrap(), transisi: None })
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
        let (data, w, h) = baca_gambar(file, w, h)?;
        Ok((self.tekstur(w, h, DXGI_FORMAT_B8G8R8A8_UNORM, w * 4, &data)?, [w as f32, h as f32]))
    }

    fn shader(&self, paket: &Paket, prop: &Prop) -> std::result::Result<ID3D11PixelShader, String> {
        let badan = match (&paket.shader, paket.jenis()) {
            (Some(s), _) => s.as_str(),
            (_, "gambar" | "video") => include_str!("gambar.hlsl"),
            _ if paket.bentuk.is_some() => include_str!("bentuk.hlsl"),
            _ => include_str!("gelombang.hlsl"),
        };
        let kode = kompilasi(&format!("{}{}\n#line 1\n{badan}", prop.define, include_str!("prelude.hlsl")), s!("ps"), s!("ps_5_0"))?;
        let mut ps = None;
        unsafe { self.dev.CreatePixelShader(&kode, None, Some(&mut ps)) }.map_err(|e| e.message())?;
        ps.ok_or("shader kosong".into())
    }

    pub fn siapkan(&self, paket: &Paket, folder: &Path, prop: Prop, w: i32, h: i32) -> std::result::Result<Kertas, String> {
        let ps = self.shader(paket, &prop)?;
        let (gambar, ukuran) = match &paket.gambar {
            Some(g) => { let (a, b) = self.muat_gambar(&folder.join(g), w, h).map_err(|e| format!("gambar tidak bisa dibuka: {}", e.message()))?; (Some(a), b) }
            None if paket.bentuk.is_some() && paket.shader.is_none() && paket.jenis() == "gelombang" => {
                let (a, b) = self.muat_gambar(&folder.join(paket.bentuk.as_ref().unwrap()), w, h).map_err(|e| format!("bentuk tidak bisa dibuka: {}", e.message()))?;
                (Some(a), b)
            }
            None => (None, [w as f32, h as f32]),
        };
        Ok(Kertas { huruf: teks::muat_font(paket), paket: paket.clone(), prop, folder: folder.into(), ps, gambar, ukuran, video: None })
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
        teks::gambar(&k.paket, &k.huruf, isi, w, h).and_then(|b| Some(TeksGpu {
            srv: Some(self.tekstur(b.w, b.h, DXGI_FORMAT_R8_UNORM, b.w, &b.data).ok()?),
            kotak: [b.x as f32, b.y as f32, b.w as f32, b.h as f32],
        })).unwrap_or_default()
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
            asal: b.asal, tetikus: m.tetikus, warna: p.warna, lengkung: p.lengkung, gelombang, kotak: teks.kotak, warna_teks: r.warna_teks.unwrap_or(p.warna_teks),
            rona: r.rona, nada: r.nada, gain: r.gain, lift: r.lift, letak: [r.zoom * (1. + r.paralaks * 0.06), r.x, r.y, r.paralaks],
            sumber: [ukuran[0], ukuran[1], r.sejajar, r.balik as u32 as f32], suara, fx: r.fx, fxw: r.fxw, spektrum: m.spektrum };
        unsafe {
            let c = &self.ctx;
            c.UpdateSubresource(&self.cb, 0, None, (&d as *const Data).cast(), 0, 0);
            self.siap_lukis(rtv, w, h, &k.ps, if r.piksel { &self.titik } else { &self.samp }, &self.cb);
            c.PSSetShaderResources(0, Some(&[srv, teks.srv.clone()]));
            c.Draw(3, 0);
        }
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
fn baca_gambar(file: &Path, w: i32, h: i32) -> Result<(Vec<u8>, i32, i32)> {
    unsafe {
        let wic = wic()?;
        let buka = wic.CreateDecoderFromFilename(&HSTRING::from(file), None, GENERIC_READ, WICDecodeMetadataCacheOnDemand)?;
        let bingkai = buka.GetFrame(0)?;
        let (mut iw, mut ih) = (0, 0);
        bingkai.GetSize(&mut iw, &mut ih)?;
        let s = (w as f64 / iw as f64).max(h as f64 / ih as f64).min(1.).min(8192. / iw.max(ih) as f64);
        let (w, h) = (((iw as f64 * s).round() as i32).max(1), ((ih as f64 * s).round() as i32).max(1));
        let skala = wic.CreateBitmapScaler()?;
        skala.Initialize(&bingkai, w as u32, h as u32, WICBitmapInterpolationModeFant)?;
        let ubah = wic.CreateFormatConverter()?;
        ubah.Initialize(&skala, &GUID_WICPixelFormat32bppBGRA, WICBitmapDitherTypeNone, None, 0., WICBitmapPaletteTypeCustom)?;
        let mut data = vec![0u8; (w * h * 4) as usize];
        ubah.CopyPixels(std::ptr::null(), (w * 4) as u32, &mut data)?;
        Ok((data, w, h))
    }
}
/// Perkecil file gambar menjadi thumbnail JPEG.
pub fn kecilkan(file: &Path, ke: &Path, w: i32, h: i32) -> Result<()> { let (d, w, h) = baca_gambar(file, w, h)?; simpan_gambar(ke, &d, w, h) }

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
    fn semua_shader_terkompilasi() {
        kompilasi(include_str!("transisi.hlsl"), s!("ps"), s!("ps_5_0")).unwrap();
        let semua: String = crate::cfg::FX.iter().map(|f| format!("#define FX_{} 1\n", f.to_uppercase())).collect();
        for badan in [include_str!("bentuk.hlsl"), include_str!("gelombang.hlsl"), include_str!("gambar.hlsl")] {
            kompilasi(&format!("{semua}#define NADA 1\n{}\n{badan}", include_str!("prelude.hlsl")), s!("ps"), s!("ps_5_0")).unwrap();
        }
    }
}
