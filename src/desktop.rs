//! Menempel di belakang ikon desktop, dan cek apakah desktop sedang ketutup.
use windows::{core::*, Win32::{Foundation::*, Graphics::{Dwm::*, Gdi::*}, UI::WindowsAndMessaging::*}};

pub struct Monitor { pub nama: String, pub penuh: RECT, pub kerja: RECT, pub utama: bool }
pub fn monitor() -> Vec<Monitor> {
    unsafe extern "system" fn cb(m: HMONITOR, _: HDC, _: *mut RECT, l: LPARAM) -> BOOL {
        let mut i = MONITORINFOEXW::default();
        i.monitorInfo.cbSize = size_of::<MONITORINFOEXW>() as u32;
        if GetMonitorInfoW(m, &mut i.monitorInfo).as_bool() {
            let nama = String::from_utf16_lossy(&i.szDevice).trim_end_matches('\0').trim_start_matches("\\\\.\\").to_string();
            (*(l.0 as *mut Vec<Monitor>)).push(Monitor { nama, penuh: i.monitorInfo.rcMonitor, kerja: i.monitorInfo.rcWork, utama: i.monitorInfo.dwFlags & 1 != 0 });
        }
        TRUE
    }
    let mut v: Vec<Monitor> = vec![];
    unsafe { let _ = EnumDisplayMonitors(HDC::default(), None, Some(cb), LPARAM(&mut v as *mut _ as isize)); }
    v
}

/// (induk, sisipkan setelah jendela ini)
fn induk() -> Option<(HWND, HWND)> {
    unsafe {
        let progman = FindWindowW(w!("Progman"), None).ok()?;
        // Pesan tak terdokumentasi yang membuat Explorer memisahkan lapisan wallpaper dari ikon.
        SendMessageTimeoutW(progman, 0x052C, WPARAM(0xD), LPARAM(1), SMTO_NORMAL, 1000, None);
        // Windows 11 24H2+: ikon tetap anak Progman, wallpaper ditaruh tepat di bawahnya.
        if let Ok(ikon) = FindWindowExW(progman, None, w!("SHELLDLL_DefView"), None) {
            return Some((progman, ikon));
        }
        // Windows lama: ikon pindah ke WorkerW, lapisan wallpaper adalah WorkerW setelahnya.
        let mut w = HWND::default();
        while let Ok(n) = FindWindowExW(None, w, w!("WorkerW"), None) {
            if FindWindowExW(n, None, w!("SHELLDLL_DefView"), None).is_ok() {
                return FindWindowExW(None, n, w!("WorkerW"), None).ok().map(|p| (p, HWND_TOP));
            }
            w = n;
        }
        None
    }
}

pub fn pasang(kelas: PCWSTR, r: &RECT) -> Option<HWND> {
    unsafe {
        let (induk, setelah) = induk()?;
        let (w, h) = (r.right - r.left, r.bottom - r.top);
        let hwnd = CreateWindowExW(WS_EX_LAYERED | WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW, kelas, w!("Wallpaper Studio"), WS_POPUP, 0, 0, w, h, None, None, None, None).ok()?;
        let _ = SetLayeredWindowAttributes(hwnd, COLORREF(0), 255, LWA_ALPHA);
        SetWindowLongPtrW(hwnd, GWL_STYLE, WS_CHILD.0 as isize);
        if SetParent(hwnd, induk).is_err() { let _ = DestroyWindow(hwnd); return None; }
        let mut p = [POINT { x: r.left, y: r.top }];
        MapWindowPoints(None, induk, &mut p);
        let _ = SetWindowPos(hwnd, setelah, p[0].x, p[0].y, w, h, SWP_NOACTIVATE | SWP_SHOWWINDOW);
        Some(hwnd)
    }
}

/// Ada bagian desktop yang benar-benar terlihat? Dicek di 9 titik, karena sebagian aplikasi
/// menyisakan jendela seukuran layar yang tembus pandang.
fn terlihat(a: &RECT) -> bool {
    (0..9).any(|i| unsafe {
        let p = POINT { x: a.left + (a.right - a.left) * (1 + 2 * (i % 3)) / 6, y: a.top + (a.bottom - a.top) * (1 + 2 * (i / 3)) / 6 };
        matches!(kelas(GetAncestor(WindowFromPoint(p), GA_ROOT)).as_str(), "Progman" | "WorkerW")
    })
}

/// Apakah jendela ini menutupi seluruh area?
fn menutupi(h: HWND, a: &RECT) -> bool {
    unsafe {
        if !IsWindowVisible(h).as_bool() || IsIconic(h).as_bool() { return false; }
        let mut r = RECT::default();
        if GetWindowRect(h, &mut r).is_err() || r.left > a.left || r.top > a.top || r.right < a.right || r.bottom < a.bottom { return false; }
        // Overlay tembus pandang (NVIDIA, Discord, dll) bukan penutup.
        let ex = GetWindowLongPtrW(h, GWL_EXSTYLE) as u32;
        if ex & (WS_EX_TRANSPARENT | WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW).0 != 0 { return false; }
        let mut selubung = 0u32;
        let _ = DwmGetWindowAttribute(h, DWMWA_CLOAKED, (&mut selubung as *mut u32).cast(), 4);
        let mut k = [0u16; 32];
        let n = GetClassNameW(h, &mut k) as usize;
        let k = String::from_utf16_lossy(&k[..n]);
        selubung == 0 && k != "Progman" && k != "WorkerW"
    }
}

/// Isi `penutup` dengan jendela yang menutupi tiap area kerja monitor, kalau ada.
/// Penutup terakhir dicek dulu, jadi semua jendela hanya didata saat keadaan berubah.
pub fn cari_penutup(area: &[RECT], penutup: &mut Vec<Option<HWND>>) {
    penutup.resize(area.len(), None);
    for (a, p) in area.iter().zip(penutup.iter_mut()) { *p = p.filter(|h| menutupi(*h, a) && !terlihat(a)); }
    if penutup.iter().all(|p| p.is_some()) { return; }
    struct Cek<'a> { area: &'a [RECT], penutup: &'a mut Vec<Option<HWND>> }
    unsafe extern "system" fn cb(h: HWND, l: LPARAM) -> BOOL {
        let c = &mut *(l.0 as *mut Cek);
        for (a, p) in c.area.iter().zip(c.penutup.iter_mut()) {
            if p.is_none() && menutupi(h, a) { *p = Some(h); }
        }
        TRUE
    }
    let mut c = Cek { area, penutup };
    unsafe { let _ = EnumWindows(Some(cb), LPARAM(&mut c as *mut _ as isize)); }
    for (a, p) in area.iter().zip(penutup.iter_mut()) { if p.is_some() && terlihat(a) { *p = None; } }
}

/// Jendela ini layar penuh (bukan sekadar maximize)?
pub fn layar_penuh(h: HWND, monitor: &RECT) -> bool {
    let mut r = RECT::default();
    unsafe { !IsZoomed(h).as_bool() && GetWindowRect(h, &mut r).is_ok() && r.left <= monitor.left && r.top <= monitor.top && r.right >= monitor.right && r.bottom >= monitor.bottom }
}
pub fn kelas(h: HWND) -> String {
    let mut k = [0u16; 64];
    let n = unsafe { GetClassNameW(h, &mut k) } as usize;
    String::from_utf16_lossy(&k[..n])
}
pub fn milik_shell(h: HWND) -> bool {
    h.is_invalid() || matches!(kelas(h).as_str(), "Progman" | "WorkerW" | "Shell_TrayWnd" | "Shell_SecondaryTrayWnd" | "XamlExplorerHostIslandWindow" | "ForegroundStaging")
}

/// Transparansi dan sembunyi ikon desktop.
pub fn ikon(opasitas: u8, sembunyi: bool) {
    unsafe {
        let Ok(progman) = FindWindowW(w!("Progman"), None) else { return };
        let mut lapis = FindWindowExW(progman, None, w!("SHELLDLL_DefView"), None).unwrap_or_default();
        let mut w = HWND::default();
        while lapis.is_invalid() {
            let Ok(n) = FindWindowExW(None, w, w!("WorkerW"), None) else { return };
            lapis = FindWindowExW(n, None, w!("SHELLDLL_DefView"), None).unwrap_or_default();
            w = n;
        }
        let Ok(daftar) = FindWindowExW(lapis, None, w!("SysListView32"), None) else { return };
        let _ = ShowWindow(daftar, if sembunyi { SW_HIDE } else { SW_SHOWNA });
        let ex = GetWindowLongPtrW(lapis, GWL_EXSTYLE);
        if ex as u32 & WS_EX_LAYERED.0 == 0 {
            if opasitas == 255 { return; }
            SetWindowLongPtrW(lapis, GWL_EXSTYLE, ex | WS_EX_LAYERED.0 as isize);
        }
        let _ = SetLayeredWindowAttributes(lapis, COLORREF(0), opasitas, LWA_ALPHA);
    }
}
