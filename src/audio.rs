//! Rekam suara yang sedang diputar komputer (loopback) untuk wallpaper reaktif, dan cek aplikasi yang bersuara.
use std::sync::{atomic::{AtomicBool, Ordering}, Arc, Mutex};
use windows::{core::*, Win32::{Media::Audio::{Endpoints::*, *}, System::Com::*}};

pub type Pita = [f32; 64];
/// Thread perekam; berhenti sendiri saat di-drop.
pub struct Perekam { data: Arc<Mutex<Pita>>, jalan: Arc<AtomicBool> }
impl Perekam {
    pub fn mulai() -> Perekam {
        let p = Perekam { data: Arc::new(Mutex::new([0.; 64])), jalan: Arc::new(AtomicBool::new(true)) };
        let (d, j) = (p.data.clone(), p.jalan.clone());
        std::thread::spawn(move || unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
            while j.load(Ordering::Relaxed) {
                // Gagal berarti perangkat audio berganti atau dicabut: coba lagi.
                let _ = rekam(&d, &j);
                *d.lock().unwrap() = [0.; 64];
                std::thread::sleep(std::time::Duration::from_secs(1));
            }
        });
        p
    }
    pub fn pita(&self) -> Pita { *self.data.lock().unwrap() }
}
impl Drop for Perekam { fn drop(&mut self) { self.jalan.store(false, Ordering::Relaxed); } }

fn perangkat() -> Result<IMMDevice> {
    unsafe { CoCreateInstance::<_, IMMDeviceEnumerator>(&MMDeviceEnumerator, None, CLSCTX_ALL)?.GetDefaultAudioEndpoint(eRender, eMultimedia) }
}

unsafe fn rekam(data: &Mutex<Pita>, jalan: &AtomicBool) -> Result<()> {
    let d = perangkat()?;
    let nama = d.GetId()?.to_string().unwrap_or_default();
    let k: IAudioClient = d.Activate(CLSCTX_ALL, None)?;
    let f = k.GetMixFormat()?;
    let (kanal, laju, bit) = ((*f).nChannels as usize, (*f).nSamplesPerSec as f32, (*f).wBitsPerSample);
    let hasil = k.Initialize(AUDCLNT_SHAREMODE_SHARED, AUDCLNT_STREAMFLAGS_LOOPBACK, 2_000_000, 0, f, None);
    CoTaskMemFree(Some(f as *const _));
    hasil?;
    // Format campuran Windows selalu float 32-bit.
    if bit != 32 || kanal == 0 { return Err(Error::empty()); }
    let c: IAudioCaptureClient = k.GetService()?;
    k.Start()?;
    let mut buf = vec![0f32; 1024];
    let mut puncak = 0.01f32;
    let mut hitung = 0u32;
    while jalan.load(Ordering::Relaxed) {
        std::thread::sleep(std::time::Duration::from_millis(25));
        let mut ada = false;
        while c.GetNextPacketSize()? > 0 {
            let (mut p, mut n, mut tanda) = (std::ptr::null_mut(), 0, 0);
            c.GetBuffer(&mut p, &mut n, &mut tanda, None, None)?;
            if tanda & AUDCLNT_BUFFERFLAGS_SILENT.0 as u32 == 0 {
                let s = std::slice::from_raw_parts(p as *const f32, n as usize * kanal);
                buf.extend(s.chunks(kanal).map(|c| c.iter().sum::<f32>() / kanal as f32));
                ada = true;
            }
            c.ReleaseBuffer(n)?;
        }
        if buf.len() > 1024 { buf.drain(..buf.len() - 1024); }
        let baru = if ada { spektrum(&buf, laju) } else { [0.; 64] };
        puncak = baru.iter().copied().fold((puncak * 0.995).max(0.01), f32::max);
        let mut d = data.lock().unwrap();
        for (a, b) in d.iter_mut().zip(baru) { let b = (b / puncak).min(1.); *a = if b > *a { *a + (b - *a) * 0.6 } else { *a + (b - *a) * 0.18 }; }
        drop(d);
        hitung += 1;
        // Ikuti kalau perangkat audio bawaan diganti.
        if hitung % 120 == 0 && perangkat()?.GetId()?.to_string().unwrap_or_default() != nama { break; }
    }
    k.Stop()
}

/// 64 pita logaritmik 40 Hz sampai 16 kHz.
fn spektrum(s: &[f32], laju: f32) -> Pita {
    const N: usize = 1024;
    let mut re: Vec<f32> = (0..N).map(|i| s[i] * (0.5 - 0.5 * (i as f32 * std::f32::consts::TAU / N as f32).cos())).collect();
    let mut im = vec![0f32; N];
    for i in 0..N { let j = i.reverse_bits() >> (usize::BITS - 10); if j > i { re.swap(i, j); } }
    let mut p = 2;
    while p <= N {
        for a in (0..N).step_by(p) { for k in 0..p / 2 {
            let (si, co) = (-std::f32::consts::TAU * k as f32 / p as f32).sin_cos();
            let (u, v) = (a + k, a + k + p / 2);
            let (x, y) = (re[v] * co - im[v] * si, re[v] * si + im[v] * co);
            (re[v], im[v]) = (re[u] - x, im[u] - y);
            re[u] += x; im[u] += y;
        }}
        p *= 2;
    }
    std::array::from_fn(|i| {
        let hz = |i: f32| 40. * 400f32.powf(i / 64.);
        let a = (hz(i as f32) * N as f32 / laju) as usize;
        let b = ((hz(i as f32 + 1.) * N as f32 / laju) as usize).clamp(a + 1, N / 2);
        // Nada tinggi secara alami lebih lemah, jadi dinaikkan sedikit.
        (a.min(b - 1)..b).map(|j| re[j].hypot(im[j])).fold(0., f32::max) * (1. + i as f32 * 0.05)
    })
}

/// PID semua proses yang sedang mengeluarkan suara.
pub fn yang_bersuara() -> Vec<u32> {
    unsafe {
        let f = || -> Result<Vec<u32>> {
            let m: IAudioSessionManager2 = perangkat()?.Activate(CLSCTX_ALL, None)?;
            let e = m.GetSessionEnumerator()?;
            let mut v = vec![];
            for i in 0..e.GetCount()? {
                let s = e.GetSession(i)?;
                if s.GetState()? == AudioSessionStateActive && s.cast::<IAudioMeterInformation>()?.GetPeakValue()? > 0.0005 { v.push(s.cast::<IAudioSessionControl2>()?.GetProcessId()?); }
            }
            Ok(v)
        };
        f().unwrap_or_default()
    }
}

#[cfg(test)]
mod tes {
    #[test]
    fn nada_masuk_pita_yang_benar() {
        let s: Vec<f32> = (0..1024).map(|i| (i as f32 * 1000. * std::f32::consts::TAU / 48000.).sin()).collect();
        let p = super::spektrum(&s, 48000.);
        let i = (0..64).max_by(|a, b| p[*a].total_cmp(&p[*b])).unwrap();
        // 1 kHz = 40 * 400^(i/64) -> i sekitar 34
        assert!((33..=35).contains(&i), "pita {i}");
    }
}
