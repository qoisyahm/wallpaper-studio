//! Komponen kecil yang dimuat Explorer lewat XAML Diagnostics: membeningkan latar taskbar Windows 11,
//! dan menggeser taskbar keluar layar di sisi mana pun (auto-hide Windows sendiri cuma mau di bawah).
//! Kode ini berjalan DI DALAM Explorer: jangan panic, dan kembalikan taskbar begitu Wallpaper Studio berhenti.
#![allow(non_snake_case)]
use windows::Win32::Graphics::Gdi::{GetMonitorInfoW, MonitorFromPoint, MONITORINFO, MONITOR_DEFAULTTOPRIMARY};
use std::{cell::RefCell, collections::HashSet, ffi::c_void, io::Write, sync::{atomic::{AtomicBool, AtomicI32, AtomicIsize, Ordering::SeqCst}, Mutex}, time::{Duration, Instant}};
use windows::{core::*, Win32::{Foundation::*, Graphics::Dwm::DwmFlush, System::{Com::*, LibraryLoader::*, Ole::*, Threading::*}, UI::WindowsAndMessaging::*}};

// Harus sama dengan src/bilah.rs.
const KELAS_INI: GUID = GUID::from_u128(0x6f1c7a52_93d4_4b0e_a6c8_2d5e8f10b7a3);
const HENTI: PCWSTR = w!("Local\\WallpaperStudioTaskbarHenti");
const WM_PULIH: u32 = WM_APP + 7;
/// wparam: 1 bening, 0 biasa.
const WM_BENING: u32 = WM_APP + 8;
/// wparam: 0 tampil, 1 sembunyi, 2 fitur dimatikan. lparam: tepi (ABE_*).
const WM_GESER: u32 = WM_APP + 9;
const WM_LANGKAH: u32 = WM_APP + 10;
/// Wallpaper Studio dibuka lagi. wparam: pid, lparam: 1 bening.
const WM_SAMBUNG: u32 = WM_APP + 11;
static CALON: Mutex<Option<(u32, bool)>> = Mutex::new(None);
static ADA_CALON: AtomicIsize = AtomicIsize::new(0);
static BENING: AtomicBool = AtomicBool::new(true);

#[repr(C)] #[derive(Clone, Copy)] pub struct Relasi { induk: u64, anak: u64, urutan: u32 }
#[repr(C)] #[derive(Clone, Copy)] pub struct Sumber { berkas: *const u16, baris: u32, kolom: u32, posisi: u32, hash: *const u16 }
// Teksnya milik pemanggil, jadi sengaja pointer mentah (bukan BSTR yang akan dibebaskan Rust).
#[repr(C)] #[derive(Clone, Copy)] pub struct Elemen { id: u64, sumber: Sumber, jenis: *const u16, nama: *const u16, anak: u32 }

#[interface("aa7a8931-80e4-4fec-8f3b-553f87b4966e")]
unsafe trait IVisualTreeServiceCallback: IUnknown {
    fn OnVisualTreeChange(&self, relasi: Relasi, elemen: Elemen, perubahan: i32) -> HRESULT;
}
#[interface("bad9eb88-ae77-4397-b948-5fa2db0a19ea")]
unsafe trait IVisualTreeServiceCallback2: IVisualTreeServiceCallback {
    fn OnElementStateChanged(&self, elemen: u64, keadaan: i32, konteks: PCWSTR) -> HRESULT;
}
// Urutan metode mengikuti xamlom.idl; yang tidak dipakai hanya mengisi tempat di vtable.
#[interface("a593b11a-d17f-48bb-8f66-83910731c8a5")]
unsafe trait IVisualTreeService: IUnknown {
    fn AdviseVisualTreeChange(&self, cb: *mut c_void) -> HRESULT;
    fn UnadviseVisualTreeChange(&self, cb: *mut c_void) -> HRESULT;
    fn GetEnums(&self) -> HRESULT;
    fn CreateInstance(&self, jenis: *const c_void, nilai: *const c_void, hasil: *mut u64) -> HRESULT;
    fn GetPropertyValuesChain(&self) -> HRESULT;
    fn SetProperty(&self, elemen: u64, nilai: u64, properti: u32) -> HRESULT;
    fn ClearProperty(&self, elemen: u64, properti: u32) -> HRESULT;
    fn GetCollectionCount(&self) -> HRESULT;
    fn GetCollectionElements(&self) -> HRESULT;
    fn AddChild(&self) -> HRESULT;
    fn RemoveChild(&self) -> HRESULT;
    fn ClearChildren(&self) -> HRESULT;
}
#[interface("130f5136-ec43-4f61-89c7-9801a36d2e95")]
unsafe trait IVisualTreeService2: IVisualTreeService {
    fn GetPropertyIndex(&self, elemen: u64, nama: PCWSTR, hasil: *mut u32) -> HRESULT;
}
#[interface("18c9e2b6-3f43-4116-9f2b-ff935d7770d2")]
unsafe trait IXamlDiagnostics: IUnknown {
    fn GetDispatcher(&self) -> HRESULT;
    fn GetUiLayer(&self) -> HRESULT;
    fn GetApplication(&self) -> HRESULT;
    fn GetIInspectableFromHandle(&self) -> HRESULT;
    fn GetHandleFromIInspectable(&self) -> HRESULT;
    fn HitTest(&self) -> HRESULT;
    fn RegisterInstance(&self) -> HRESULT;
    fn GetInitializationData(&self, hasil: *mut *mut c_void) -> HRESULT;
}

/// Catatan pendek di samping DLL, ditulis ulang tiap kali terpasang.
fn catat(baru: bool, s: &str) {
    let mut p = [0u16; 512];
    let n = unsafe { GetModuleFileNameW(modul(), &mut p) } as usize;
    let mut j = std::path::PathBuf::from(String::from_utf16_lossy(p.get(..n).unwrap_or_default()));
    j.set_extension("log");
    if let Ok(mut f) = std::fs::OpenOptions::new().create(true).write(true).append(!baru).truncate(baru).open(j) { let _ = writeln!(f, "{s}"); }
}
fn modul() -> HMODULE {
    let mut m = HMODULE::default();
    unsafe { let _ = GetModuleHandleExW(GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS | GET_MODULE_HANDLE_EX_FLAG_UNCHANGED_REFCOUNT, PCWSTR(modul as *const u16), &mut m); }
    m
}
/// Nama file DLL ini, supaya Wallpaper Studio bisa membedakan versi yang masih menempel di Explorer.
fn versi() -> String {
    let mut p = [0u16; 512];
    let n = unsafe { GetModuleFileNameW(modul(), &mut p) } as usize;
    String::from_utf16_lossy(&p[..n]).rsplit('\\').next().unwrap_or_default().to_lowercase()
}
unsafe fn teks(p: *const u16) -> String { if p.is_null() { String::new() } else { PCWSTR(p).to_string().unwrap_or_default() } }

/// Keadaan per thread XAML. Elemen hanya boleh disentuh dari thread pemiliknya.
#[derive(Default)]
struct Keadaan { jendela: HWND, layanan: Option<IVisualTreeService2>, dalam: HashSet<u64>, diubah: Vec<(u64, u32)> }
thread_local! { static KEADAAN: RefCell<Keadaan> = RefCell::default(); }
/// Satu jendela pesan per thread XAML, supaya pemulihan bisa dijalankan di sana.
static JENDELA: Mutex<Vec<isize>> = Mutex::new(vec![]);

// ---- Geser taskbar ----
/// Tepi tempat taskbar menempel: 0 kiri, 1 atas, 2 kanan, 3 bawah (sama dengan ABE_*).
static TEPI: AtomicI32 = AtomicI32::new(1);
static ASLI: AtomicIsize = AtomicIsize::new(0);
static AKTIF: AtomicBool = AtomicBool::new(false);
/// Berapa piksel taskbar sedang digeser keluar layar, dan ke mana tujuannya.
static GESER: AtomicI32 = AtomicI32::new(0);
static TUJUAN: AtomicI32 = AtomicI32::new(0);
/// Gerakan yang sedang jalan: waktu mulai, dari, ke, lama dalam detik.
static GERAK: Mutex<Option<(Instant, i32, i32, f32)>> = Mutex::new(None);
/// Sedang memindahkan taskbar sendiri: Explorer tidak diberi tahu, supaya tidak menolak atau menghitung ulang area kerja.
static SENDIRI: AtomicBool = AtomicBool::new(false);

fn bilah() -> HWND { unsafe { FindWindowW(w!("Shell_TrayWnd"), None).unwrap_or_default() } }
unsafe extern "system" fn proc_bilah(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    if SENDIRI.load(SeqCst) && matches!(m, WM_WINDOWPOSCHANGING | WM_WINDOWPOSCHANGED) { return LRESULT(0); }
    // Kalau diteruskan, Explorer langsung memasang lagi area kerja versinya.
    if AKTIF.load(SeqCst) && m == WM_SETTINGCHANGE && w.0 == SPI_SETWORKAREA.0 as usize { return LRESULT(0); }
    let asli: WNDPROC = std::mem::transmute(ASLI.load(SeqCst));
    let r = CallWindowProcW(asli, h, m, w, l);
    // Explorer selalu mengembalikan taskbar ke tepi, jadi posisinya diganti setelah Explorer selesai menghitung.
    if m == WM_WINDOWPOSCHANGING && AKTIF.load(SeqCst) && l.0 != 0 {
        let p = &mut *(l.0 as *mut WINDOWPOS);
        let mut k = RECT::default();
        let _ = GetWindowRect(h, &mut k);
        let (lebar, tinggi) = if p.flags.contains(SWP_NOSIZE) { (k.right - k.left, k.bottom - k.top) } else { (p.cx, p.cy) };
        // Kalau taskbar dipindah ke sisi lain lewat Pengaturan, jangan ditahan.
        if !p.flags.contains(SWP_NOMOVE) && di_tepi(p.x, p.y, lebar, tinggi) { (p.x, p.y) = tempat(lebar, tinggi); }
    }
    r
}
fn monitor() -> MONITORINFO {
    let mut m = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
    unsafe { let _ = GetMonitorInfoW(MonitorFromPoint(POINT::default(), MONITOR_DEFAULTTOPRIMARY), &mut m); }
    m
}
/// Letak taskbar seukuran ini di tepinya, setelah digeser.
fn tempat(lebar: i32, tinggi: i32) -> (i32, i32) {
    let (m, g) = (monitor().rcMonitor, GESER.load(SeqCst));
    match TEPI.load(SeqCst) {
        0 => (m.left - g, m.top),
        2 => (m.right - lebar + g, m.top),
        3 => (m.left, m.bottom - tinggi + g),
        _ => (m.left, m.top - g),
    }
}
/// Apakah letak ini memang di tepi yang sedang diurus, di layar maupun sudah tergeser?
fn di_tepi(x: i32, y: i32, lebar: i32, tinggi: i32) -> bool {
    let m = monitor().rcMonitor;
    match TEPI.load(SeqCst) {
        0 => tinggi > lebar && x <= m.left,
        2 => tinggi > lebar && x >= m.right - lebar,
        3 => lebar > tinggi && y >= m.bottom - tinggi,
        _ => lebar > tinggi && y <= m.top,
    }
}
/// Pasang lagi area kerja di samping taskbar.
unsafe fn area_kerja(tebal: i32) {
    let mut m = monitor();
    let (lama, r) = (m.rcWork, m.rcMonitor);
    match TEPI.load(SeqCst) {
        0 => m.rcWork.left = r.left + tebal,
        2 => m.rcWork.right = r.right - tebal,
        3 => m.rcWork.bottom = r.bottom - tebal,
        _ => m.rcWork.top = r.top + tebal,
    }
    if m.rcWork == lama { return; }
    let _ = SystemParametersInfoW(SPI_SETWORKAREA, 0, Some((&mut m.rcWork as *mut RECT).cast()), SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0));
    // Tanpa menunggu jawaban tiap jendela, supaya taskbar tidak tersendat.
    let _ = SendNotifyMessageW(HWND_BROADCAST, WM_SETTINGCHANGE, WPARAM(SPI_SETWORKAREA.0 as usize), None);
}
unsafe fn kotak(b: HWND) -> RECT { let mut r = RECT::default(); let _ = GetWindowRect(b, &mut r); r }
unsafe fn tebal(b: HWND) -> i32 { let r = kotak(b); (r.right - r.left).min(r.bottom - r.top) }
unsafe fn pindah(b: HWND) {
    let r = kotak(b);
    let (x, y) = tempat(r.right - r.left, r.bottom - r.top);
    SENDIRI.store(true, SeqCst);
    let _ = SetWindowPos(b, None, x, y, 0, 0, SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE);
    SENDIRI.store(false, SeqCst);
}
unsafe fn geser(h: HWND, mode: usize, tepi: i32) {
    let b = bilah();
    if b.is_invalid() || (mode == 2 && !AKTIF.load(SeqCst)) { return; }
    if mode == 2 {
        if let Ok(mut g) = GERAK.lock() { *g = None; }
        GESER.store(0, SeqCst);
        TUJUAN.store(0, SeqCst);
        // Kalau pengguna baru memindah taskbar ke sisi lain, Explorer sudah mengaturnya sendiri.
        let r = kotak(b);
        let masih = di_tepi(r.left, r.top, r.right - r.left, r.bottom - r.top);
        if masih { pindah(b); }
        AKTIF.store(false, SeqCst);
        if masih { area_kerja(tebal(b)); }
        return catat(false, "geser mati");
    }
    if tepi != TEPI.load(SeqCst) {
        if AKTIF.load(SeqCst) { geser(h, 2, 0); }
        TEPI.store(tepi, SeqCst);
    }
    let r = kotak(b);
    if !di_tepi(r.left, r.top, r.right - r.left, r.bottom - r.top) { return; }
    if ASLI.load(SeqCst) == 0 {
        ASLI.store(GetWindowLongPtrW(b, GWLP_WNDPROC), SeqCst);
        SetWindowLongPtrW(b, GWLP_WNDPROC, proc_bilah as *const () as isize);
    }
    if !AKTIF.swap(true, SeqCst) { catat(false, &format!("geser nyala, tepi {tepi}, tebal {}", tebal(b))); }
    // Area kerja penuh dipasang oleh Wallpaper Studio: kalau dari dalam Explorer, langsung diambil balik.
    let t = if mode == 1 { tebal(b) } else { 0 };
    if TUJUAN.swap(t, SeqCst) != t { mulai_gerak(h, t, tebal(b)); }
}
/// Posisi dihitung dari waktu, jadi frame yang terlewat tidak mengubah kecepatan. False: sudah sampai.
unsafe fn langkah() -> bool {
    let Ok(mut g) = GERAK.lock() else { return false };
    let Some((mulai, dari, ke, lama)) = *g else { return false };
    let x = (mulai.elapsed().as_secs_f32() / lama).min(1.);
    let y = (dari as f32 + (ke - dari) as f32 * x).round() as i32;
    if x >= 1. { *g = None; }
    drop(g);
    if GESER.swap(y, SeqCst) != y { pindah(bilah()); }
    x < 1.
}
/// Gerakan bawaan Windows (diukur 2026-12-28): kecepatan rata, 200 ms muncul dan 400 ms sembunyi.
unsafe fn mulai_gerak(h: HWND, ke: i32, tebal: i32) {
    let dari = GESER.load(SeqCst);
    let penuh = if ke == 0 { 0.2 } else { 0.4 };
    let lama = (penuh * (ke - dari).abs() as f32 / tebal.max(1) as f32).max(0.001);
    let Ok(mut g) = GERAK.lock() else { return };
    // Kalau berbalik di tengah jalan, pemicu yang sedang jalan tinggal melanjutkan.
    if g.replace((Instant::now(), dari, ke, lama)).is_some() { return; }
    drop(g);
    let h = h.0 as isize;
    // DwmFlush menunggu frame layar berikutnya; ditunggu di thread lain supaya taskbar tetap responsif.
    std::thread::spawn(move || loop {
        if DwmFlush().is_err() { std::thread::sleep(Duration::from_millis(7)); }
        if SendMessageW(HWND(h as *mut c_void), WM_LANGKAH, None, None).0 != 1 { return; }
    });
}

unsafe extern "system" fn proc(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    match m {
        WM_LANGKAH => return LRESULT(langkah() as isize),
        WM_GESER => geser(h, w.0, l.0 as i32),
        WM_BENING => {
            BENING.store(w.0 == 1, SeqCst);
            let k = KEADAAN.with(|k| k.try_borrow().map(|k| (k.layanan.clone(), k.diubah.clone())).unwrap_or_default());
            if let Some(s) = &k.0 { for (e, p) in &k.1 { if w.0 == 1 { let r = nolkan(s, *e, *p); catat(false, &format!("bening {e:x}: {r:?}")); } else { let r = s.ClearProperty(*e, *p); catat(false, &format!("biasa {e:x}: {r:?}")); } } }
        }
        WM_PULIH => {
            geser(h, 2, 0);
            BENING.store(false, SeqCst);
            let k = KEADAAN.with(|k| k.try_borrow().map(|k| (k.layanan.clone(), k.diubah.clone())).unwrap_or_default());
            if let Some(s) = &k.0 { for (e, p) in &k.1 { let r = s.ClearProperty(*e, *p); catat(false, &format!("pulih {e:x}: {r:?}")); } }
        }
        WM_SAMBUNG => {
            if let Ok(mut c) = CALON.lock() { *c = Some((w.0 as u32, l.0 == 1)); }
            let _ = SetEvent(HANDLE(ADA_CALON.load(SeqCst) as *mut c_void));
        }
        _ => return DefWindowProcW(h, m, w, l),
    }
    LRESULT(1)
}
unsafe fn siapkan_jendela(s: &IVisualTreeService2) {
    let kosong = KEADAAN.with(|k| k.try_borrow().is_ok_and(|k| k.jendela.is_invalid()));
    if !kosong { return; }
    let hi: HINSTANCE = modul().into();
    RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(proc), lpszClassName: w!("WallpaperStudioTaskbar"), hInstance: hi, ..Default::default() });
    let Ok(h) = CreateWindowExW(WINDOW_EX_STYLE(0), w!("WallpaperStudioTaskbar"), &HSTRING::from(versi()), WINDOW_STYLE(0), 0, 0, 0, 0, HWND_MESSAGE, None, hi, None) else { return };
    KEADAAN.with(|k| if let Ok(mut k) = k.try_borrow_mut() { k.jendela = h; k.layanan = Some(s.clone()); });
    if let Ok(mut j) = JENDELA.lock() { j.push(h.0 as isize); }
}

/// Opacity 0, bukan ganti Fill: Explorer mengisi ulang Fill saat tema berubah, tapi tidak menyentuh Opacity.
unsafe fn beningkan(s: &IVisualTreeService2, e: u64, nama: &str) {
    let mut p = 0u32;
    let r = s.GetPropertyIndex(e, w!("Windows.UI.Xaml.UIElement.Opacity"), &mut p);
    if r.is_err() { return catat(false, &format!("{nama}: Opacity tidak ada {r:?}")); }
    siapkan_jendela(s);
    KEADAAN.with(|k| if let Ok(mut k) = k.try_borrow_mut() { k.diubah.push((e, p)); });
    if BENING.load(SeqCst) { let r = nolkan(s, e, p); catat(false, &format!("{nama} {e:x}: {r:?}")); }
}
unsafe fn nolkan(s: &IVisualTreeService2, e: u64, p: u32) -> HRESULT {
    let mut nol = 0u64;
    let nilai = BSTR::from("0");
    let mut r = E_FAIL;
    for jenis in ["Windows.Foundation.Double", "Double"] {
        let jenis = BSTR::from(jenis);
        r = s.CreateInstance(std::mem::transmute_copy(&jenis), std::mem::transmute_copy(&nilai), &mut nol);
        if r.is_ok() { break; }
    }
    if r.is_ok() { r = s.SetProperty(e, nol, p); }
    r
}

#[implement(IVisualTreeServiceCallback, IVisualTreeServiceCallback2)]
struct Pengamat { layanan: IVisualTreeService2 }
impl IVisualTreeServiceCallback_Impl for Pengamat_Impl {
    unsafe fn OnVisualTreeChange(&self, r: Relasi, e: Elemen, perubahan: i32) -> HRESULT {
        if perubahan != 0 {
            KEADAAN.with(|k| if let Ok(mut k) = k.try_borrow_mut() { if k.dalam.remove(&e.id) { k.diubah.retain(|d| d.0 != e.id); } });
            return S_OK;
        }
        let jenis = teks(e.jenis);
        // Yang lain bernama HoverFlyoutBackgroundControl: latar pratinjau jendela, biarkan.
        let latar = jenis == "Taskbar.TaskbarBackground" && teks(e.nama) == "BackgroundControl";
        let dalam = latar || KEADAAN.with(|k| k.try_borrow().is_ok_and(|k| k.dalam.contains(&r.induk)));
        if !dalam { return S_OK; }
        KEADAAN.with(|k| if let Ok(mut k) = k.try_borrow_mut() { k.dalam.insert(e.id); });
        let nama = teks(e.nama);
        catat(false, &format!("  {jenis} \"{nama}\""));
        if matches!(nama.as_str(), "BackgroundFill" | "BackgroundStroke") { beningkan(&self.layanan, e.id, &nama); }
        S_OK
    }
}
impl IVisualTreeServiceCallback2_Impl for Pengamat_Impl {
    unsafe fn OnElementStateChanged(&self, _: u64, _: i32, _: PCWSTR) -> HRESULT { S_OK }
}

/// Memulihkan taskbar tiap kali Wallpaper Studio mati atau meminta berhenti, lalu menunggu dibuka lagi.
/// Sambungannya sengaja tidak dilepas: memasang berulang kali di Explorer yang sama pernah membuatnya crash.
unsafe fn jalan(situs: IUnknown) {
    let data = situs.cast::<IXamlDiagnostics>().ok().and_then(|d| {
        let mut b = std::ptr::null_mut();
        d.GetInitializationData(&mut b).ok().ok()?;
        Some(BSTR::from_raw(b.cast()).to_string())
    }).unwrap_or_default();
    // Isinya "pid,bening".
    let (pid, bening) = data.split_once(',').unwrap_or((&data, "1"));
    let pid = pid.parse::<u32>().unwrap_or(0);
    BENING.store(bening == "1", SeqCst);
    let Ok(ada) = CreateEventW(None, false, false, None) else { return };
    ADA_CALON.store(ada.0 as isize, SeqCst);
    let mut induk = match OpenProcess(PROCESS_SYNCHRONIZE, false, pid) { Ok(h) => h, Err(e) => return catat(false, &format!("aplikasi {pid} tidak ketemu: {e}")) };
    let Ok(henti) = CreateEventW(None, true, false, HENTI) else { return };
    let layanan = match situs.cast::<IVisualTreeService2>() { Ok(l) => l, Err(e) => return catat(false, &format!("layanan: {e}")) };
    let cb: IVisualTreeServiceCallback = Pengamat { layanan: layanan.clone() }.into();
    let r = layanan.AdviseVisualTreeChange(cb.as_raw());
    catat(false, &format!("amati: {r:?}"));
    let semua = |pesan: u32, nilai: usize| {
        let j = JENDELA.lock().map(|j| j.clone()).unwrap_or_default();
        for h in j { SendMessageTimeoutW(HWND(h as _), pesan, WPARAM(nilai), None, SMTO_ABORTIFHUNG, 3000, None); }
    };
    while r.is_ok() {
        WaitForMultipleObjects(&[henti, induk], false, INFINITE);
        let _ = CloseHandle(induk);
        semua(WM_PULIH, 0);
        catat(false, "tidur");
        loop {
            WaitForSingleObject(ada, INFINITE);
            let Some((pid, bening)) = CALON.lock().ok().and_then(|mut c| c.take()) else { continue };
            let Ok(p) = OpenProcess(PROCESS_SYNCHRONIZE, false, pid) else { continue };
            induk = p;
            semua(WM_BENING, bening as usize);
            catat(false, &format!("disambung lagi ke {pid}"));
            break;
        }
    }
    let _ = CloseHandle(induk);
    let _ = CloseHandle(henti);
}

#[implement(IObjectWithSite)]
struct Pintu;
impl IObjectWithSite_Impl for Pintu_Impl {
    fn SetSite(&self, situs: Option<&IUnknown>) -> Result<()> {
        if let Some(s) = situs {
            catat(true, "terhubung");
            // Advise harus dari thread lain; dari thread XAML bisa saling tunggu.
            let s = Kirim(s.clone());
            let _ = std::thread::Builder::new().spawn(move || { let s = s; unsafe { jalan(s.0) } });
        }
        Ok(())
    }
    fn GetSite(&self, _: *const GUID, _: *mut *mut c_void) -> Result<()> { Err(E_NOTIMPL.into()) }
}
struct Kirim(IUnknown);
unsafe impl Send for Kirim {}

#[implement(IClassFactory)]
struct Pabrik;
impl IClassFactory_Impl for Pabrik_Impl {
    fn CreateInstance(&self, luar: Option<&IUnknown>, iid: *const GUID, hasil: *mut *mut c_void) -> Result<()> {
        if luar.is_some() { return Err(CLASS_E_NOAGGREGATION.into()); }
        let p: IObjectWithSite = Pintu.into();
        unsafe { p.query(iid, hasil).ok() }
    }
    fn LockServer(&self, _: BOOL) -> Result<()> { Ok(()) }
}
#[no_mangle]
unsafe extern "system" fn DllGetClassObject(kelas: *const GUID, iid: *const GUID, hasil: *mut *mut c_void) -> HRESULT {
    if *kelas != KELAS_INI { return CLASS_E_CLASSNOTAVAILABLE; }
    let f: IClassFactory = Pabrik.into();
    f.query(iid, hasil)
}
/// Tidak pernah dilepas: Explorer bisa masih memegang pointer ke kode ini.
#[no_mangle]
extern "system" fn DllCanUnloadNow() -> HRESULT { S_FALSE }
