//! Urusan Windows: autostart, hotkey, proses, media, screensaver, thumbnail.
use std::{collections::HashMap, path::{Path, PathBuf}, sync::{atomic::{AtomicBool, Ordering}, Arc, Mutex}, time::Duration};
use windows::{core::*, Media::Control::*, Win32::{Foundation::*, Graphics::Gdi::*, System::{Com::*, Diagnostics::ToolHelp::*, Power::*, Registry::*, SystemInformation::*, Threading::*},
    UI::{Input::KeyboardAndMouse::*, Shell::*, WindowsAndMessaging::*}}};

const RUN: PCWSTR = w!("Software\\Microsoft\\Windows\\CurrentVersion\\Run");
const DESKTOP: PCWSTR = w!("Control Panel\\Desktop");

fn tulis_reg(kunci: PCWSTR, nama: PCWSTR, isi: &str) {
    let v: Vec<u16> = isi.encode_utf16().chain([0]).collect();
    unsafe { let _ = RegSetKeyValueW(HKEY_CURRENT_USER, kunci, nama, REG_SZ.0, Some(v.as_ptr().cast()), v.len() as u32 * 2); }
}
fn baca_reg(kunci: PCWSTR, nama: PCWSTR) -> Option<String> {
    let mut b = [0u16; 1024];
    let mut n = size_of_val(&b) as u32;
    unsafe { RegGetValueW(HKEY_CURRENT_USER, kunci, nama, RRF_RT_REG_SZ, None, Some(b.as_mut_ptr().cast()), Some(&mut n)).ok().ok()?; }
    Some(String::from_utf16_lossy(&b[..b.iter().position(|c| *c == 0).unwrap_or(0)]))
}
fn exe() -> PathBuf { std::env::current_exe().unwrap_or_default() }

pub fn autostart() -> bool { baca_reg(RUN, w!("Wallpaper Studio")).is_some() }
pub fn atur_autostart(nyala: bool) {
    if nyala { tulis_reg(RUN, w!("Wallpaper Studio"), &format!("\"{}\" --diam", exe().display())); }
    else { unsafe { let _ = RegDeleteKeyValueW(HKEY_CURRENT_USER, RUN, w!("Wallpaper Studio")); } }
}

/// Screensaver Windows harus berupa file .scr, jadi exe-nya disalin.
pub fn atur_saver(nyala: bool, menit: u32) -> std::result::Result<(), String> {
    let scr = exe().with_file_name("Wallpaper Studio.scr");
    let milik_kita = baca_reg(DESKTOP, w!("SCRNSAVE.EXE")).is_some_and(|v| v.eq_ignore_ascii_case(&scr.to_string_lossy()));
    unsafe {
        if nyala {
            std::fs::copy(exe(), &scr).map_err(|e| format!("gagal menyiapkan screensaver: {e}"))?;
            tulis_reg(DESKTOP, w!("SCRNSAVE.EXE"), &scr.to_string_lossy());
            let _ = SystemParametersInfoW(SPI_SETSCREENSAVETIMEOUT, menit.clamp(1, 600) * 60, None, SPIF_UPDATEINIFILE | SPIF_SENDCHANGE);
            let _ = SystemParametersInfoW(SPI_SETSCREENSAVEACTIVE, 1, None, SPIF_UPDATEINIFILE | SPIF_SENDCHANGE);
        } else if milik_kita {
            // Hanya dilepas kalau memang punya Wallpaper Studio, supaya screensaver lain tidak ikut mati.
            let _ = RegDeleteKeyValueW(HKEY_CURRENT_USER, DESKTOP, w!("SCRNSAVE.EXE"));
        }
    }
    Ok(())
}

pub fn tema_terang() -> bool {
    let (mut v, mut n) = (1u32, 4u32);
    unsafe { let _ = RegGetValueW(HKEY_CURRENT_USER, w!("Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize"), w!("AppsUseLightTheme"), RRF_RT_REG_DWORD, None, Some((&mut v as *mut u32).cast()), Some(&mut n)); }
    v != 0
}

/// "Show desktop icons" dimatikan pengguna di Windows? Kalau ya, jangan pernah dimunculkan lagi.
pub fn ikon_dimatikan() -> bool {
    let (mut v, mut n) = (0u32, 4u32);
    unsafe { let _ = RegGetValueW(HKEY_CURRENT_USER, w!("Software\\Microsoft\\Windows\\CurrentVersion\\Explorer\\Advanced"), w!("HideIcons"), RRF_RT_REG_DWORD, None, Some((&mut v as *mut u32).cast()), Some(&mut n)); }
    v != 0
}

/// "Ctrl+Alt+P" menjadi kode Windows.
pub fn urai_hotkey(s: &str) -> Option<(HOT_KEY_MODIFIERS, u32)> {
    let mut m = MOD_NOREPEAT;
    let mut vk = None;
    for b in s.split('+').map(str::trim) {
        match b {
            "Ctrl" => m |= MOD_CONTROL, "Alt" => m |= MOD_ALT, "Shift" => m |= MOD_SHIFT, "Win" => m |= MOD_WIN,
            _ => vk = Some(match b {
                "Space" => 0x20, "PageUp" => 0x21, "PageDown" => 0x22, "End" => 0x23, "Home" => 0x24,
                "ArrowLeft" => 0x25, "ArrowUp" => 0x26, "ArrowRight" => 0x27, "ArrowDown" => 0x28, "Insert" => 0x2D, "Delete" => 0x2E,
                _ if b.len() == 1 && b.as_bytes()[0].is_ascii_alphanumeric() => b.as_bytes()[0].to_ascii_uppercase() as u32,
                _ => 0x6F + b.strip_prefix('F')?.parse::<u32>().ok().filter(|n| (1..=24).contains(n))?,
            }),
        }
    }
    let vk = vk?;
    // Tanpa Ctrl/Alt/Win, tombol biasa akan tercuri dari semua aplikasi. Tombol F boleh sendirian.
    if (m & (MOD_CONTROL | MOD_ALT | MOD_WIN)).0 == 0 && vk < 0x70 { return None; }
    Some((m, vk))
}

/// Nama exe huruf kecil per PID.
pub fn proses() -> HashMap<u32, String> {
    let mut v = HashMap::new();
    unsafe {
        let Ok(s) = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) else { return v };
        let mut e = PROCESSENTRY32W { dwSize: size_of::<PROCESSENTRY32W>() as u32, ..Default::default() };
        let mut ok = Process32FirstW(s, &mut e).is_ok();
        while ok {
            let n = e.szExeFile.iter().position(|c| *c == 0).unwrap_or(0);
            v.insert(e.th32ProcessID, String::from_utf16_lossy(&e.szExeFile[..n]).to_lowercase());
            ok = Process32NextW(s, &mut e).is_ok();
        }
        let _ = CloseHandle(s);
    }
    v
}
pub fn pid(h: HWND) -> u32 { let mut p = 0; unsafe { GetWindowThreadProcessId(h, Some(&mut p)); } p }

/// (sedang memakai baterai, persen)
pub fn baterai() -> (bool, u32) {
    let mut s = SYSTEM_POWER_STATUS::default();
    unsafe { let _ = GetSystemPowerStatus(&mut s); }
    (s.ACLineStatus == 0, if s.BatteryLifePercent > 100 { 100 } else { s.BatteryLifePercent as u32 })
}
#[derive(Default)]
pub struct Cpu { diam: u64, total: u64 }
impl Cpu {
    pub fn persen(&mut self) -> u32 {
        let (mut i, mut k, mut u) = Default::default();
        unsafe { let _ = GetSystemTimes(Some(&mut i), Some(&mut k), Some(&mut u)); }
        let n = |f: FILETIME| (f.dwHighDateTime as u64) << 32 | f.dwLowDateTime as u64;
        let (diam, total) = (n(i), n(k) + n(u));
        let (d, t) = (diam.saturating_sub(self.diam), total.saturating_sub(self.total));
        (self.diam, self.total) = (diam, total);
        if t == 0 { 0 } else { (100 - (d * 100 / t).min(100)) as u32 }
    }
}
pub fn ram() -> u32 {
    let mut m = MEMORYSTATUSEX { dwLength: size_of::<MEMORYSTATUSEX>() as u32, ..Default::default() };
    unsafe { let _ = GlobalMemoryStatusEx(&mut m); }
    m.dwMemoryLoad
}

/// Judul dan artis lagu yang sedang diputar (Spotify, browser, dll).
pub struct Media { data: Arc<Mutex<(String, String)>>, jalan: Arc<AtomicBool> }
impl Media {
    pub fn mulai() -> Media {
        let m = Media { data: Default::default(), jalan: Arc::new(AtomicBool::new(true)) };
        let (d, j) = (m.data.clone(), m.jalan.clone());
        std::thread::spawn(move || {
            unsafe { let _ = CoInitializeEx(None, COINIT_MULTITHREADED); }
            let ambil = || -> Result<(String, String)> {
                let s = GlobalSystemMediaTransportControlsSessionManager::RequestAsync()?.get()?.GetCurrentSession()?;
                if s.GetPlaybackInfo()?.PlaybackStatus()? != GlobalSystemMediaTransportControlsSessionPlaybackStatus::Playing { return Ok(Default::default()); }
                let p = s.TryGetMediaPropertiesAsync()?.get()?;
                Ok((p.Title()?.to_string(), p.Artist()?.to_string()))
            };
            while j.load(Ordering::Relaxed) {
                *d.lock().unwrap() = ambil().unwrap_or_default();
                std::thread::sleep(Duration::from_secs(2));
            }
        });
        m
    }
    pub fn baca(&self) -> (String, String) { self.data.lock().unwrap().clone() }
}
impl Drop for Media { fn drop(&mut self) { self.jalan.store(false, Ordering::Relaxed); } }

pub fn prioritas(rendah: bool) { unsafe { let _ = SetPriorityClass(GetCurrentProcess(), if rendah { BELOW_NORMAL_PRIORITY_CLASS } else { NORMAL_PRIORITY_CLASS }); } }

pub fn folder_foto() -> PathBuf {
    let d = unsafe { SHGetKnownFolderPath(&FOLDERID_Pictures, KF_FLAG_DEFAULT, None).ok().and_then(|p| { let s = p.to_string().ok(); CoTaskMemFree(Some(p.0.cast())); s }) };
    let d = PathBuf::from(d.unwrap_or_default()).join("Wallpaper Studio");
    let _ = std::fs::create_dir_all(&d);
    d
}
pub fn folder_lokal() -> PathBuf { PathBuf::from(std::env::var_os("LOCALAPPDATA").unwrap_or_default()).join("Wallpaper Studio") }
pub fn jadikan_wallpaper(f: &Path) -> bool {
    let mut v: Vec<u16> = f.to_string_lossy().encode_utf16().chain([0]).collect();
    unsafe { SystemParametersInfoW(SPI_SETDESKWALLPAPER, 0, Some(v.as_mut_ptr().cast()), SPIF_UPDATEINIFILE | SPIF_SENDCHANGE).is_ok() }
}
pub fn buka(p: &str) { unsafe { ShellExecuteW(None, w!("open"), &HSTRING::from(p), None, None, SW_SHOWNORMAL); } }

/// Thumbnail dari Explorer (untuk video). Mengembalikan piksel BGRA.
pub fn thumbnail(f: &Path, w: i32, h: i32) -> Result<(Vec<u8>, i32, i32)> {
    unsafe {
        let i: IShellItemImageFactory = SHCreateItemFromParsingName(&HSTRING::from(f), None)?;
        let b = i.GetImage(SIZE { cx: w, cy: h }, SIIGBF_THUMBNAILONLY | SIIGBF_BIGGERSIZEOK)?;
        let mut info = BITMAP::default();
        GetObjectW(b, size_of::<BITMAP>() as i32, Some((&mut info as *mut BITMAP).cast()));
        let (w, h) = (info.bmWidth, info.bmHeight.abs());
        let mut bi = BITMAPINFO { bmiHeader: BITMAPINFOHEADER { biSize: size_of::<BITMAPINFOHEADER>() as u32, biWidth: w, biHeight: -h, biPlanes: 1, biBitCount: 32, ..Default::default() }, ..Default::default() };
        let mut data = vec![0u8; (w * h * 4) as usize];
        let dc = GetDC(None);
        let n = GetDIBits(dc, b, 0, h as u32, Some(data.as_mut_ptr().cast()), &mut bi, DIB_RGB_COLORS);
        ReleaseDC(None, dc);
        let _ = DeleteObject(b);
        if n == 0 { Err(Error::empty()) } else { Ok((data, w, h)) }
    }
}

/// Pindahkan file/folder ke Recycle Bin.
pub fn buang(f: &[PathBuf]) -> bool {
    let mut dari: Vec<u16> = f.iter().filter(|p| p.exists()).flat_map(|p| p.to_string_lossy().encode_utf16().chain([0]).collect::<Vec<_>>()).collect();
    if dari.is_empty() { return true; }
    dari.push(0);
    let mut op = SHFILEOPSTRUCTW { wFunc: FO_DELETE, pFrom: PCWSTR(dari.as_ptr()), fFlags: (FOF_ALLOWUNDO | FOF_NOCONFIRMATION | FOF_SILENT | FOF_NOERRORUI).0 as u16, ..Default::default() };
    unsafe { SHFileOperationW(&mut op) == 0 }
}

#[cfg(test)]
mod tes {
    use super::*;
    #[test]
    fn hotkey() {
        assert_eq!(urai_hotkey("Ctrl+Alt+P"), Some((MOD_NOREPEAT | MOD_CONTROL | MOD_ALT, 0x50)));
        assert_eq!(urai_hotkey("F8").unwrap().1, 0x77);
        assert_eq!(urai_hotkey("Win+ArrowRight").unwrap().1, 0x27);
        for s in ["P", "Shift+A", "Ctrl", "Ctrl+Ngawur", "F25", ""] { assert!(urai_hotkey(s).is_none(), "{s}"); }
    }
}
