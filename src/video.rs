//! Video lewat Media Foundation, didekode di GPU dan disalin langsung ke tekstur.
use std::{path::Path, sync::Once};
use windows::{core::*, Win32::{Foundation::*, Graphics::{Direct3D11::*, Dxgi::Common::*}, Media::MediaFoundation::*, System::Com::*, UI::WindowsAndMessaging::PostMessageW}};

/// Dikirim ke jendela utama: wParam 1 = video selesai, 2 = gagal dibuka.
pub const WM_VIDEO: u32 = 0x8000 + 3;

#[implement(IMFMediaEngineNotify)]
struct Kabar { utama: isize }
impl IMFMediaEngineNotify_Impl for Kabar_Impl {
    fn EventNotify(&self, e: u32, _: usize, _: u32) -> Result<()> {
        let kode = if e == MF_MEDIA_ENGINE_EVENT_ENDED.0 as u32 { 1 } else if e == MF_MEDIA_ENGINE_EVENT_ERROR.0 as u32 { 2 } else { return Ok(()) };
        unsafe { let _ = PostMessageW(HWND(self.utama as *mut _), WM_VIDEO, WPARAM(kode), LPARAM(0)); }
        Ok(())
    }
}

fn mulai() {
    static MULAI: Once = Once::new();
    MULAI.call_once(|| unsafe { let _ = MFStartup(MF_VERSION, MFSTARTUP_LITE); });
}

/// Ambil satu frame (BGRA) untuk pratinjau. Awal video sering hitam, jadi dicari yang sudah ada gambarnya.
pub fn satu_frame(file: &Path) -> Result<(Vec<u8>, i32, i32)> {
    mulai();
    unsafe {
        let mut a = None;
        MFCreateAttributes(&mut a, 1)?;
        let a = a.unwrap();
        a.SetUINT32(&MF_SOURCE_READER_ENABLE_VIDEO_PROCESSING, 1)?;
        let baca = MFCreateSourceReaderFromURL(&HSTRING::from(file), &a)?;
        let alur = MF_SOURCE_READER_FIRST_VIDEO_STREAM.0 as u32;
        let t = MFCreateMediaType()?;
        t.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Video)?;
        t.SetGUID(&MF_MT_SUBTYPE, &MFVideoFormat_RGB32)?;
        baca.SetCurrentMediaType(alur, None, &t)?;
        let t = baca.GetCurrentMediaType(alur)?;
        let u = t.GetUINT64(&MF_MT_FRAME_SIZE)?;
        let (w, h) = ((u >> 32) as usize, u as u32 as usize);
        let langkah = t.GetUINT32(&MF_MT_DEFAULT_STRIDE).unwrap_or(0) as i32;
        let mut hasil = Err(Error::from(E_FAIL));
        for _ in 0..30 {
            let (mut tanda, mut s) = (0, None);
            baca.ReadSample(alur, 0, None, Some(&mut tanda), None, Some(&mut s))?;
            if tanda & MF_SOURCE_READERF_ENDOFSTREAM.0 as u32 != 0 { break; }
            let Some(s) = s else { continue };
            // Baris di memori bisa lebih lebar dari gambarnya, atau disusun dari bawah.
            let b = s.ConvertToContiguousBuffer()?;
            let (mut p, mut n) = (std::ptr::null_mut(), 0);
            b.Lock(&mut p, None, Some(&mut n))?;
            // Dekoder bisa memberi frame yang dibulatkan ke kelipatan 16 tanpa menyebutkannya di langkahnya.
            let penuh = w.next_multiple_of(16) * 4;
            let baris = if n as usize == penuh * h.next_multiple_of(16) { penuh } else if langkah != 0 { langkah.unsigned_abs() as usize } else { w * 4 };
            let cukup = baris >= w * 4 && n as usize >= baris * h;
            let data: Vec<u8> = if cukup { (0..h).map(|y| if langkah < 0 { h - 1 - y } else { y }).flat_map(|y| std::slice::from_raw_parts(p.add(y * baris), w * 4)).copied().collect() } else { vec![] };
            b.Unlock()?;
            if data.is_empty() { break; }
            let terang = data.iter().step_by(997).any(|v| *v > 24 && *v < 255);
            hasil = Ok((data, w as i32, h as i32));
            if terang { break; }
        }
        hasil
    }
}

pub struct Video {
    mesin: IMFMediaEngine, _manajer: IMFDXGIDeviceManager, tekstur: Option<ID3D11Texture2D>,
    pub srv: Option<ID3D11ShaderResourceView>, pub w: u32, pub h: u32, jalan: bool, pts: i64,
}
impl Video {
    pub fn buka(dev: &ID3D11Device, file: &Path, utama: HWND, ulang: bool) -> Result<Video> {
        mulai();
        unsafe {
            let _ = dev.cast::<ID3D11Multithread>()?.SetMultithreadProtected(true);
            let (mut token, mut manajer) = (0, None);
            MFCreateDXGIDeviceManager(&mut token, &mut manajer)?;
            let manajer = manajer.unwrap();
            manajer.ResetDevice(dev, token)?;
            let mut a = None;
            MFCreateAttributes(&mut a, 3)?;
            let a = a.unwrap();
            let kabar: IMFMediaEngineNotify = Kabar { utama: utama.0 as isize }.into();
            a.SetUnknown(&MF_MEDIA_ENGINE_CALLBACK, &kabar)?;
            a.SetUnknown(&MF_MEDIA_ENGINE_DXGI_MANAGER, &manajer)?;
            a.SetUINT32(&MF_MEDIA_ENGINE_VIDEO_OUTPUT_FORMAT, DXGI_FORMAT_B8G8R8A8_UNORM.0 as u32)?;
            let pabrik: IMFMediaEngineClassFactory = CoCreateInstance(&CLSID_MFMediaEngineClassFactory, None, CLSCTX_INPROC_SERVER)?;
            let mesin = pabrik.CreateInstance(0, &a)?;
            mesin.SetLoop(ulang)?;
            mesin.SetSource(&BSTR::from(file.to_string_lossy().as_ref()))?;
            Ok(Video { mesin, _manajer: manajer, tekstur: None, srv: None, w: 16, h: 9, jalan: false, pts: -1 })
        }
    }
    pub fn atur(&self, laju: f32, volume: f32, bisu: bool, ulang: bool) {
        unsafe {
            let _ = self.mesin.SetDefaultPlaybackRate(laju as f64);
            let _ = self.mesin.SetPlaybackRate(laju as f64);
            let _ = self.mesin.SetVolume(volume as f64);
            let _ = self.mesin.SetMuted(bisu);
            let _ = self.mesin.SetLoop(ulang);
        }
    }
    pub fn jalankan(&mut self, jalan: bool) {
        if jalan == self.jalan { return; }
        self.jalan = jalan;
        unsafe { let _ = if jalan { self.mesin.Play() } else { self.mesin.Pause() }; }
    }
    /// true kalau ada frame baru.
    pub fn frame(&mut self, dev: &ID3D11Device) -> bool {
        unsafe {
            // S_FALSE (belum ada frame) juga dianggap Ok oleh crate, jadi bandingkan waktunya.
            let Ok(pts) = self.mesin.OnVideoStreamTick() else { return false };
            if pts == self.pts || !self.mesin.HasVideo().as_bool() { return false; }
            self.pts = pts;
            if self.tekstur.is_none() {
                let (mut w, mut h) = (0, 0);
                if self.mesin.GetNativeVideoSize(Some(&mut w), Some(&mut h)).is_err() || w == 0 || h == 0 { return false; }
                let (mut t, mut srv) = (None, None);
                let d = D3D11_TEXTURE2D_DESC { Width: w, Height: h, MipLevels: 1, ArraySize: 1, Format: DXGI_FORMAT_B8G8R8A8_UNORM,
                    SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 }, BindFlags: (D3D11_BIND_RENDER_TARGET | D3D11_BIND_SHADER_RESOURCE).0 as u32, ..Default::default() };
                if dev.CreateTexture2D(&d, None, Some(&mut t)).is_err() || dev.CreateShaderResourceView(t.as_ref().unwrap(), None, Some(&mut srv)).is_err() { return false; }
                (self.tekstur, self.srv, self.w, self.h) = (t, srv, w, h);
            }
            let r = RECT { left: 0, top: 0, right: self.w as i32, bottom: self.h as i32 };
            self.mesin.TransferVideoFrame(self.tekstur.as_ref().unwrap(), None, &r, None).is_ok()
        }
    }
}
impl Drop for Video { fn drop(&mut self) { unsafe { let _ = self.mesin.Shutdown(); } } }
