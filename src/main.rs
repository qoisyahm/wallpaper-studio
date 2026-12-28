#![windows_subsystem = "windows"]
//! Wallpaper Studio: live wallpaper ringan.
mod app; mod audio; mod bilah; mod cfg; mod desktop; mod paket; mod render; mod sistem; mod teks; mod ui; mod video; mod web;

use app::App;
use std::{cell::RefCell, collections::VecDeque, path::PathBuf, time::{Duration, Instant}};
use windows::{core::*, Win32::{Foundation::*, System::{Com::*, LibraryLoader::GetModuleHandleW, Power::*, Recovery::*, RemoteDesktop::*, SystemServices::GUID_CONSOLE_DISPLAY_STATE, Threading::*},
    UI::{HiDpi::*, WindowsAndMessaging::*}}};

pub enum Aksi { Menu, Galeri, GaleriTutup, GaleriUkuran, Ui(serde_json::Value), Jatuh(Vec<PathBuf>), Hotkey(usize), VideoSelesai, VideoGagal,
    EnvSiap(web::Env), EnvGagal(String), Kontrol(HWND, web::Kontrol), WebSuara(HWND), JendelaTutup(HWND), Pasang, Ikon, Kunci(bool), Layar(bool), Keluar }

// Window procedure dan callback hanya mengantre aksi; semua dikerjakan di loop utama, jadi tidak ada reentrancy.
thread_local! { static ANTRE: RefCell<VecDeque<Aksi>> = RefCell::default(); }
pub fn kirim(a: Aksi) { ANTRE.with_borrow_mut(|q| q.push_back(a)); }

pub const WM_TRAY: u32 = WM_APP + 1;
const WM_BUKA: u32 = WM_APP + 2;
const KELAS: PCWSTR = w!("WallpaperStudioUtama");
pub const KELAS_LAYAR: PCWSTR = w!("WallpaperStudioLayar");
pub const KELAS_JENDELA: PCWSTR = w!("WallpaperStudioJendela");
pub const KELAS_SAVER: PCWSTR = w!("WallpaperStudioSaver");
pub const KELAS_GALERI: PCWSTR = w!("WallpaperStudioGaleri");

unsafe extern "system" fn proc(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    thread_local! { static TASKBAR: u32 = unsafe { RegisterWindowMessageW(w!("TaskbarCreated")) }; }
    match m {
        WM_TRAY if l.0 as u32 == WM_RBUTTONUP => kirim(Aksi::Menu),
        WM_TRAY if l.0 as u32 == WM_LBUTTONUP => kirim(Aksi::Galeri),
        WM_BUKA => kirim(Aksi::Galeri),
        WM_HOTKEY => kirim(Aksi::Hotkey(w.0)),
        video::WM_VIDEO => kirim(if w.0 == 1 { Aksi::VideoSelesai } else { Aksi::VideoGagal }),
        WM_DISPLAYCHANGE => kirim(Aksi::Pasang),
        WM_WTSSESSION_CHANGE if w.0 as u32 == WTS_SESSION_LOCK => kirim(Aksi::Kunci(true)),
        WM_WTSSESSION_CHANGE if w.0 as u32 == WTS_SESSION_UNLOCK => kirim(Aksi::Kunci(false)),
        WM_POWERBROADCAST if w.0 as u32 == PBT_POWERSETTINGCHANGE => {
            let s = &*(l.0 as *const POWERBROADCAST_SETTING);
            if s.PowerSetting == GUID_CONSOLE_DISPLAY_STATE { kirim(Aksi::Layar(s.Data[0] != 0)); }
            return LRESULT(1);
        }
        WM_CLOSE | WM_ENDSESSION => kirim(Aksi::Keluar),
        // Explorer restart: jendela wallpaper ikut hilang, jadi pasang ulang semuanya.
        _ if m == TASKBAR.with(|t| *t) => { kirim(Aksi::Ikon); kirim(Aksi::Pasang); }
        _ => return DefWindowProcW(h, m, w, l),
    }
    LRESULT(0)
}
unsafe extern "system" fn proc_layar(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT { DefWindowProcW(h, m, w, l) }
unsafe extern "system" fn proc_jendela(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    if m == WM_DESTROY { kirim(Aksi::JendelaTutup(h)); }
    DefWindowProcW(h, m, w, l)
}
unsafe extern "system" fn proc_galeri(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    match m {
        WM_SIZE => kirim(Aksi::GaleriUkuran),
        WM_DESTROY => kirim(Aksi::GaleriTutup),
        WM_GETMINMAXINFO => {
            let s = GetDpiForWindow(h) as i32;
            (*(l.0 as *mut MINMAXINFO)).ptMinTrackSize = POINT { x: 900 * s / 96, y: 560 * s / 96 };
        }
        _ => return DefWindowProcW(h, m, w, l),
    }
    LRESULT(0)
}
/// Screensaver keluar begitu ada gerakan atau tombol.
unsafe extern "system" fn proc_saver(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    thread_local! { static AWAL: RefCell<Option<isize>> = RefCell::default(); }
    match m {
        WM_KEYDOWN | WM_SYSKEYDOWN | WM_LBUTTONDOWN | WM_RBUTTONDOWN | WM_MBUTTONDOWN | WM_MOUSEWHEEL => kirim(Aksi::Keluar),
        // Windows mengirim satu WM_MOUSEMOVE saat jendela muncul, jadi bandingkan posisinya.
        WM_MOUSEMOVE => AWAL.with_borrow_mut(|a| {
            let p = |v: isize| (v as i16 as i32, (v >> 16) as i16 as i32);
            let (x, y) = p(l.0);
            let (ax, ay) = p(*a.get_or_insert(l.0));
            if (x - ax).abs() + (y - ay).abs() > 12 { kirim(Aksi::Keluar); }
        }),
        WM_SETCURSOR => { SetCursor(None); return LRESULT(1); }
        _ => return DefWindowProcW(h, m, w, l),
    }
    LRESULT(0)
}

fn main() -> Result<()> {
    let arg: Vec<String> = std::env::args().skip(1).map(|a| a.to_lowercase()).collect();
    let ada = |s: &str| arg.iter().any(|a| a == s);
    // Panggilan Windows untuk .scr: /s jalan, /c setelan, /p pratinjau kecil (tidak didukung).
    if arg.first().is_some_and(|a| a.starts_with("/p")) { return Ok(()); }
    let saver = ada("/s");
    std::panic::set_hook(Box::new(|i| { app::catat(&i.to_string()); }));
    unsafe {
        let _satu = CreateMutexW(None, false, if saver { w!("Local\\WallpaperStudioSaver") } else { w!("Local\\WallpaperStudioWallpaper") })?;
        if GetLastError() == ERROR_ALREADY_EXISTS {
            if !saver { if let Ok(h) = FindWindowW(KELAS, None) { let _ = PostMessageW(h, WM_BUKA, WPARAM(0), LPARAM(0)); } }
            return Ok(());
        }
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        // EcoQoS: Windows menjadwalkan proses ini di core hemat daya.
        let eco = PROCESS_POWER_THROTTLING_STATE { Version: PROCESS_POWER_THROTTLING_CURRENT_VERSION,
            ControlMask: PROCESS_POWER_THROTTLING_EXECUTION_SPEED, StateMask: PROCESS_POWER_THROTTLING_EXECUTION_SPEED };
        let _ = SetProcessInformation(GetCurrentProcess(), ProcessPowerThrottling, (&eco as *const PROCESS_POWER_THROTTLING_STATE).cast(), size_of_val(&eco) as u32);

        let hi = GetModuleHandleW(None)?.into();
        let ikon = app::muat_ikon();
        let kursor = LoadCursorW(None, IDC_ARROW)?;
        for (n, p) in [(KELAS, proc as unsafe extern "system" fn(HWND, u32, WPARAM, LPARAM) -> LRESULT), (KELAS_LAYAR, proc_layar), (KELAS_JENDELA, proc_jendela), (KELAS_SAVER, proc_saver), (KELAS_GALERI, proc_galeri)] {
            RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(p), lpszClassName: n, hInstance: hi, hIcon: ikon, hCursor: kursor, ..Default::default() });
        }
        let utama = CreateWindowExW(WS_EX_TOOLWINDOW, if saver { KELAS_LAYAR } else { KELAS }, w!("Wallpaper Studio"), WS_POPUP, 0, 0, 0, 0, None, None, hi, None)?;
        if !saver {
            let _ = WTSRegisterSessionNotification(utama, NOTIFY_FOR_THIS_SESSION);
            let _ = RegisterPowerSettingNotification(HANDLE(utama.0), &GUID_CONSOLE_DISPLAY_STATE, DEVICE_NOTIFY_WINDOW_HANDLE);
            let _ = RegisterApplicationRestart(w!("--diam"), REGISTER_APPLICATION_RESTART_FLAGS(0));
        }
        let mut app = App::baru(utama, ikon, saver).inspect_err(|e| { app::pesan(None, &format!("Kartu grafis tidak bisa dipakai: {}", e.message()), MB_ICONERROR); })?;
        // Untuk mengukur beban: tetap menggambar walau desktop tertutup.
        app.selalu = ada("--selalu");
        app.mulai();
        if !saver && !ada("--diam") { kirim(Aksi::Galeri); }

        let jam = CreateWaitableTimerExW(None, None, CREATE_WAITABLE_TIMER_HIGH_RESOLUTION, TIMER_ALL_ACCESS.0)?;
        let (mut cek, mut berikut) = (Instant::now(), Instant::now());
        'utama: loop {
            let mut m = MSG::default();
            while PeekMessageW(&mut m, None, 0, 0, PM_REMOVE).as_bool() {
                let _ = TranslateMessage(&m);
                DispatchMessageW(&m);
            }
            while let Some(a) = ANTRE.with_borrow_mut(|q| q.pop_front()) {
                if !app.jalankan(a) { break 'utama; }
                // Keadaan mungkin berubah, jadi nilai ulang sekarang juga.
                cek = Instant::now();
                berikut = berikut.min(cek);
            }
            let kini = Instant::now();
            if kini >= cek { app.periksa(); cek = kini + Duration::from_millis(400); }
            if kini >= berikut {
                app.bingkai();
                berikut = (berikut + app.sela()).max(Instant::now());
            }
            // Layar mati atau terkunci: tidur total sampai ada pesan.
            if app.tidur() { app.cfg.simpan(true); let _ = WaitMessage(); continue; }
            let tunggu = berikut.min(cek).saturating_duration_since(Instant::now()).as_nanos() as i64 / 100;
            SetWaitableTimer(jam, &-tunggu.max(1), 0, None, None, false)?;
            MsgWaitForMultipleObjects(Some(&[jam]), false, INFINITE, QS_ALLINPUT);
        }
        app.tutup();
        Ok(())
    }
}
