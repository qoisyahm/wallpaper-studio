//! Taskbar transparan dan sembunyi otomatis di sisi mana pun: menitipkan taskbar.dll (folder taskbar/) ke Explorer lewat XAML Diagnostics.
//! DLL itu mengembalikan taskbar sendiri saat diminta berhenti atau saat proses ini mati.
use std::{sync::{atomic::{AtomicU32, Ordering::SeqCst}, Arc}, time::{Duration, Instant}};
use windows::{core::*, Win32::{Foundation::*, Graphics::Gdi::*, System::{LibraryLoader::*, Threading::*}, UI::{Input::KeyboardAndMouse::*, Shell::*, WindowsAndMessaging::*}}};
use crate::desktop;

// Nilai-nilai ini harus sama dengan taskbar/src/lib.rs.
const KELAS: GUID = GUID::from_u128(0x6f1c7a52_93d4_4b0e_a6c8_2d5e8f10b7a3);
const HENTI: PCWSTR = w!("Local\\WallpaperStudioTaskbarHenti");
const KELAS_DLL: PCWSTR = w!("WallpaperStudioTaskbar");
const WM_BENING: u32 = WM_APP + 8;
const WM_GESER: u32 = WM_APP + 9;
const WM_SAMBUNG: u32 = WM_APP + 11;
const TIDAK_ADA: HRESULT = HRESULT(0x80070490u32 as i32);

type Pasang = unsafe extern "system" fn(PCWSTR, u32, PCWSTR, PCWSTR, GUID, PCWSTR) -> HRESULT;

/// Explorer tidak pernah melepas DLL yang sudah dimuat, jadi tiap versi punya nama sendiri; pakai yang terbaru.
fn dll() -> HSTRING {
    let f = std::fs::read_dir(crate::paket::akar()).into_iter().flatten().flatten()
        .filter(|e| { let n = e.file_name().to_string_lossy().to_lowercase(); n.starts_with("taskbar-") && n.ends_with(".dll") })
        .max_by_key(|e| e.metadata().and_then(|m| m.modified()).ok()).map(|e| e.path()).unwrap_or_default();
    HSTRING::from(f.as_os_str())
}

fn sekali(dll: &HSTRING, bening: bool) -> Result<()> {
    // Masih menempel dari sebelumnya: cukup disambung lagi.
    if let Some(h) = jendela_dll() { return unsafe { PostMessageW(h, WM_SAMBUNG, WPARAM(std::process::id() as usize), LPARAM(bening as isize)) }; }
    if umur_explorer().is_none_or(|u| u < Duration::from_secs(10)) { return Err(Error::new(TIDAK_ADA, "taskbar belum siap")); }
    unsafe {
        let mut pid = 0;
        GetWindowThreadProcessId(FindWindowW(w!("Shell_TrayWnd"), None)?, Some(&mut pid));
        let x = LoadLibraryExW(w!("Windows.UI.Xaml.dll"), None, LOAD_LIBRARY_SEARCH_SYSTEM32)?;
        let hasil = match GetProcAddress(x, s!("InitializeXamlDiagnosticsEx")) {
            None => Err(Error::from_win32()),
            Some(f) => {
                let f: Pasang = std::mem::transmute(f);
                let data = HSTRING::from(format!("{},{}", std::process::id(), bening as u8));
                // Nama sambungan yang belum tersedia dijawab "tidak ada", jadi coba nomor berikutnya.
                let mut r = TIDAK_ADA;
                for i in 1..=50 {
                    let nama = HSTRING::from(format!("VisualDiagConnection{i}"));
                    r = f(PCWSTR(nama.as_ptr()), pid, w!(""), PCWSTR(dll.as_ptr()), KELAS, PCWSTR(data.as_ptr()));
                    if r != TIDAK_ADA { break; }
                }
                r.ok()
            }
        };
        // XAML cuma dipakai untuk memasang; lepas lagi supaya memori tetap kecil.
        let _ = FreeLibrary(x);
        hasil
    }
}

fn jendela_dll() -> Option<HWND> {
    static NAMA: std::sync::OnceLock<HSTRING> = std::sync::OnceLock::new();
    let nama = NAMA.get_or_init(|| HSTRING::from(dll().to_string().rsplit('\\').next().unwrap_or_default().to_lowercase()));
    unsafe { FindWindowExW(HWND_MESSAGE, None, KELAS_DLL, nama).ok() }
}
/// Umur proses Explorer pemilik taskbar. Dipasang terlalu dini, isi taskbar belum lengkap dan tidak ketemu.
fn umur_explorer() -> Option<Duration> {
    unsafe {
        let mut pid = 0;
        GetWindowThreadProcessId(FindWindowW(w!("Shell_TrayWnd"), None).ok()?, Some(&mut pid));
        let p = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
        let (mut a, mut b, mut c, mut d) = (FILETIME::default(), FILETIME::default(), FILETIME::default(), FILETIME::default());
        let r = GetProcessTimes(p, &mut a, &mut b, &mut c, &mut d);
        let _ = CloseHandle(p);
        r.ok()?;
        let t = |f: FILETIME| (f.dwHighDateTime as u64) << 32 | f.dwLowDateTime as u64;
        Some(Duration::from_nanos(t(windows::Win32::System::SystemInformation::GetSystemTimeAsFileTime()).saturating_sub(t(a)) * 100))
    }
}
fn suruh(pesan: u32, nilai: usize, tepi: u32) { if let Some(h) = jendela_dll() { unsafe { let _ = PostMessageW(h, pesan, WPARAM(nilai), LPARAM(tepi as isize)); } } }

/// Tepi taskbar. Ditanyakan ke Explorer, karena posisi jendelanya sedang kita geser.
/// None: tidak ketahuan, atau auto-hide bawaan Windows sedang jalan (cuma bisa di bawah), biar Windows yang urus.
fn tepi_bilah() -> Option<u32> {
    let mut d = APPBARDATA { cbSize: size_of::<APPBARDATA>() as u32, ..Default::default() };
    unsafe { (SHAppBarMessage(ABM_GETTASKBARPOS, &mut d) != 0 && SHAppBarMessage(ABM_GETSTATE, &mut d) as u32 & ABS_AUTOHIDE == 0).then_some(d.uEdge) }
}
fn monitor_utama() -> Option<MONITORINFO> {
    let mut m = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
    unsafe { GetMonitorInfoW(MonitorFromPoint(POINT::default(), MONITOR_DEFAULTTOPRIMARY), &mut m).as_bool().then_some(m) }
}
/// Aplikasi yang dimaksimalkan memakai seluruh layar, termasuk tempat taskbar yang sedang sembunyi.
/// Jangan diubah-ubah saat Start atau panel dibuka: tiap perubahan membuat Windows macet 0,1 sampai 1,7 detik
/// dan menggeser jendela yang dimaksimalkan (diukur 2026-12-31).
/// Sengaja tanpa WM_SETTINGCHANGE: begitu diumumkan, Explorer memasang lagi area kerja versinya, dan aplikasi ikut bergeser.
fn area(tepi: u32) {
    let Some(mut m) = monitor_utama() else { return };
    let (lama, r) = (m.rcWork, m.rcMonitor);
    match tepi {
        ABE_LEFT => m.rcWork.left = r.left,
        ABE_RIGHT => m.rcWork.right = r.right,
        ABE_BOTTOM => m.rcWork.bottom = r.bottom,
        _ => m.rcWork.top = r.top,
    }
    if m.rcWork == lama { return; }
    unsafe { let _ = SystemParametersInfoW(SPI_SETWORKAREA, 0, Some((&mut m.rcWork as *mut RECT).cast()), SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0)); }
    rapikan(&m, tepi);
}
/// Sesuaikan jendela yang sudah dimaksimalkan di monitor utama dengan area kerja sekarang.
fn rapikan(m: &MONITORINFO, tepi: u32) {
    unsafe extern "system" fn tiap(h: HWND, l: LPARAM) -> BOOL {
        let (m, tegak) = &*(l.0 as *const (MONITORINFO, bool));
        let (mut r, k, w) = (RECT::default(), m.rcMonitor, m.rcWork);
        if IsWindowVisible(h).as_bool() && IsZoomed(h).as_bool() && GetWindowRect(h, &mut r).is_ok() {
            // Tebal bingkai dibaca dari sisi yang tidak terpengaruh taskbar.
            let (b, lawan) = if *tegak { (k.top - r.top, r.bottom - k.bottom) } else { (k.left - r.left, r.right - k.right) };
            let t = RECT { left: w.left - b, top: w.top - b, right: w.right + b, bottom: w.bottom + b };
            let di_sini = r.left < k.right && r.right > k.left && r.top < k.bottom && r.bottom > k.top;
            if di_sini && (0..=20).contains(&b) && (lawan - b).abs() <= 1 && r != t {
                let _ = SetWindowPos(h, None, t.left, t.top, t.right - t.left, t.bottom - t.top, SWP_NOZORDER | SWP_NOACTIVATE | SWP_ASYNCWINDOWPOS);
            }
        }
        true.into()
    }
    let isi = (*m, tepi == ABE_LEFT || tepi == ABE_RIGHT);
    unsafe { let _ = EnumWindows(Some(tiap), LPARAM(&isi as *const _ as isize)); }
}
/// Lokasi program pemilik jendela, huruf kecil. Kosong kalau tidak ketahuan.
fn program(h: HWND) -> String {
    unsafe {
        let Ok(k) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, crate::sistem::pid(h)) else { return String::new() };
        let (mut b, mut n) = ([0u16; 512], 512);
        let ok = QueryFullProcessImageNameW(k, PROCESS_NAME_WIN32, PWSTR(b.as_mut_ptr()), &mut n).is_ok();
        let _ = CloseHandle(k);
        if ok { String::from_utf16_lossy(&b[..n as usize]).to_lowercase() } else { String::new() }
    }
}
/// Start, pencarian, notifikasi, dan panel cepat milik Windows.
fn panel_windows(h: HWND) -> bool {
    if desktop::kelas(h) != "Windows.UI.Core.CoreWindow" && desktop::kelas(h) != "ControlCenterWindow" { return false; }
    let s = program(h);
    ["startmenuexperiencehost.exe", "searchhost.exe", "shellexperiencehost.exe", "shellhost.exe"].iter().any(|x| s.ends_with(x))
}
fn milik_bilah(h: HWND) -> bool {
    matches!(desktop::kelas(h).as_str(), "XamlExplorerHostIslandWindow" | "XamlExplorerHostIslandWindow_WASDK" | "TopLevelWindowForOverflowXamlIsland" | "NotifyIconOverflowWindow" | "TaskListThumbnailWnd" | "#32768" | "tooltips_class32")
}

/// Pencarian menempatkan diri dari area kerja, jadi terbuka di balik taskbar. Geser ke sampingnya.
/// Start dan panel cepat tidak perlu: keduanya sudah menghitung letak taskbar sendiri.
fn geser_pencarian(tepi: u32, tebal: i32, mon: &RECT) {
    let mut h = HWND::default();
    unsafe {
        while let Ok(k) = FindWindowExW(None, h, w!("Windows.UI.Core.CoreWindow"), None) {
            h = k;
            let mut r = RECT::default();
            if !IsWindowVisible(h).as_bool() || GetWindowRect(h, &mut r).is_err() { continue; }
            // Yang memenuhi layar bukan panel pencarian.
            if r.right - r.left >= mon.right - mon.left - tebal || r.bottom - r.top > mon.bottom - mon.top - tebal { continue; }
            let (x, y) = match tepi {
                ABE_LEFT => (r.left.max(mon.left + tebal), r.top),
                ABE_RIGHT => (r.left.min(mon.right - tebal - (r.right - r.left)), r.top),
                ABE_BOTTOM => (r.left, r.top.min(mon.bottom - tebal - (r.bottom - r.top))),
                _ => (r.left, r.top.max(mon.top + tebal)),
            };
            if (x, y) != (r.left, r.top) && program(h).ends_with("\\searchhost.exe") {
                let _ = SetWindowPos(h, None, x, y, 0, 0, SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE | SWP_ASYNCWINDOWPOS);
            }
        }
    }
}

/// Menentukan kapan taskbar muncul. Yang menggeser dan memulihkan adalah DLL-nya.
fn awasi(hidup: impl Fn() -> bool) {
    const SELA: Duration = Duration::from_millis(30);
    let (mut tampak, mut hitung, mut cek, mut tepi) = (true, 0u32, None::<Instant>, None::<u32>);
    let mut panel = (HWND::default(), false);
    while hidup() {
        std::thread::sleep(SELA);
        // Selama ada aplikasi layar penuh di depan (game, film), jangan sentuh taskbar sama sekali.
        let fg = unsafe { GetForegroundWindow() };
        let Some(mon) = monitor_utama().map(|m| m.rcMonitor) else { continue };
        if fg != panel.0 { panel = (fg, panel_windows(fg)); }
        if !desktop::milik_shell(fg) && !panel.1 && desktop::layar_penuh(fg, &mon) { std::thread::sleep(Duration::from_millis(450)); continue; }
        let Ok(b) = (unsafe { FindWindowW(w!("Shell_TrayWnd"), None) }) else { continue };
        let mut r = RECT::default();
        if unsafe { GetWindowRect(b, &mut r) }.is_err() { continue; }
        let tebal = (r.right - r.left).min(r.bottom - r.top);
        if cek.is_none_or(|c| c.elapsed() > Duration::from_secs(1)) {
            cek = Some(Instant::now());
            let ada = jendela_dll().is_some();
            let kini = if ada { tepi_bilah() } else { None };
            if kini != tepi {
                if let (Some(t), true) = (tepi, ada) { suruh(WM_GESER, 2, t); }
                (tampak, hitung, tepi) = (true, 0, kini);
                // Beri waktu Explorer dan DLL selesai sebelum mulai di sisi yang baru.
                continue;
            }
            // Diulang tiap detik, karena Explorer kadang menghitung ulang area kerja.
            if let Some(t) = tepi { suruh(WM_GESER, !tampak as usize, t); }
        }
        let Some(t) = tepi else { continue };
        let mut c = POINT::default();
        if unsafe { GetCursorPos(&mut c) }.is_err() { continue; }
        // Jarak kursor dari tepi taskbar; cuma dihitung kalau kursornya di monitor ini.
        let di_monitor = c.x >= mon.left && c.x < mon.right && c.y >= mon.top && c.y < mon.bottom;
        let jarak = match t { ABE_LEFT => c.x - mon.left, ABE_RIGHT => mon.right - 1 - c.x, ABE_BOTTOM => mon.bottom - 1 - c.y, _ => c.y - mon.top };
        area(t);
        if panel.1 { geser_pencarian(t, tebal, &mon); }
        let ingin = panel.1 || unsafe {
            if tampak {
                let bawah = GetAncestor(WindowFromPoint(c), GA_ROOT);
                (di_monitor && jarak < tebal) || milik_bilah(bawah) || milik_bilah(fg) || FindWindowW(w!("#32768"), None).is_ok_and(|m| IsWindowVisible(m).as_bool())
            } else {
                // Dua piksel terluar, selebar garis yang disisakan Windows. Jangan muncul saat menyeret sesuatu.
                di_monitor && jarak <= 1 && GetAsyncKeyState(VK_LBUTTON.0 as i32) >= 0
            }
        };
        hitung = if ingin != tampak { hitung + 1 } else { 0 };
        // Jeda seperti Windows: muncul setelah sekitar 60 ms di tepi, sembunyi setelah sekitar 150 ms ditinggal.
        if hitung >= if ingin { if panel.1 { 1 } else { 2 } } else { 5 } {
            tampak = ingin;
            hitung = 0;
            suruh(WM_GESER, !tampak as usize, t);
        }
    }
    if let Some(t) = tepi {
        suruh(WM_GESER, 2, t);
        // Beri waktu DLL mengembalikan area kerja, lalu kembalikan jendela yang dimaksimalkan ke samping taskbar.
        std::thread::sleep(Duration::from_millis(300));
        if let Some(m) = monitor_utama() { rapikan(&m, t); }
    }
}

pub struct Bilah { henti: HANDLE, urutan: Arc<AtomicU32>, awas: Arc<AtomicU32>, bening: bool, sembunyi: bool, nyala: bool, sejak: Option<Instant>, jatuh: u32 }
impl Bilah {
    pub fn baru() -> Bilah {
        Bilah { henti: unsafe { CreateEventW(None, true, false, HENTI) }.unwrap_or_default(), urutan: Arc::default(), awas: Arc::default(), bening: false, sembunyi: false, nyala: false, sejak: None, jatuh: 0 }
    }
    pub fn atur(&mut self, bening: bool, sembunyi: bool) {
        if sembunyi != self.sembunyi {
            self.sembunyi = sembunyi;
            let ini = self.awas.fetch_add(1, SeqCst) + 1;
            let awas = self.awas.clone();
            if sembunyi { std::thread::spawn(move || awasi(|| awas.load(SeqCst) == ini)); }
        }
        let nyala = bening || sembunyi;
        if nyala && self.nyala && bening != self.bening { suruh(WM_BENING, bening as usize, 0); }
        self.bening = bening;
        if nyala == self.nyala { return; }
        self.nyala = nyala;
        let ini = self.urutan.fetch_add(1, SeqCst) + 1;
        if !nyala { unsafe { let _ = SetEvent(self.henti); } return; }
        unsafe { let _ = ResetEvent(self.henti); }
        self.sejak = Some(Instant::now());
        let urutan = self.urutan.clone();
        let dll = dll();
        // Saat login taskbar bisa belum siap, jadi coba lagi selama sekitar semenit.
        std::thread::spawn(move || for i in 1..=20 {
            if urutan.load(SeqCst) != ini { return; }
            match sekali(&dll, bening) {
                Ok(()) => return,
                Err(e) if i == 20 => crate::app::catat(&format!("Taskbar transparan gagal dipasang: {e}")),
                Err(_) => std::thread::sleep(Duration::from_secs(3)),
            }
        });
    }
    /// Explorer baru mulai lagi, jadi pasangan lama hilang. False: Explorer berkali-kali jatuh
    /// tak lama setelah dipasang, sebaiknya fitur ini dimatikan.
    pub fn explorer_baru(&mut self) -> bool {
        if !self.nyala { return true; }
        self.nyala = false;
        self.jatuh = if self.sejak.is_some_and(|s| s.elapsed() < Duration::from_secs(60)) { self.jatuh + 1 } else { 0 };
        self.jatuh < 2
    }
}
