//! Uji manual: pasang <dll> <detik>. Setelah program ini selesai, taskbar harus kembali seperti semula.
use windows::{core::*, Win32::{System::LibraryLoader::*, UI::WindowsAndMessaging::*}};
type Pasang = unsafe extern "system" fn(PCWSTR, u32, PCWSTR, PCWSTR, GUID, PCWSTR) -> HRESULT;
fn main() {
    let a: Vec<String> = std::env::args().collect();
    unsafe {
        let mut pid = 0;
        GetWindowThreadProcessId(FindWindowW(w!("Shell_TrayWnd"), None).unwrap(), Some(&mut pid));
        let x = LoadLibraryExW(w!("Windows.UI.Xaml.dll"), None, LOAD_LIBRARY_SEARCH_SYSTEM32).unwrap();
        let f: Pasang = std::mem::transmute(GetProcAddress(x, s!("InitializeXamlDiagnosticsEx")).unwrap());
        let (dll, data) = (HSTRING::from(&a[1]), HSTRING::from(std::process::id().to_string()));
        let t = std::time::Instant::now();
        for i in 1..=500 {
            let nama = HSTRING::from(format!("VisualDiagConnection{i}"));
            let r = f(PCWSTR(nama.as_ptr()), pid, w!(""), PCWSTR(dll.as_ptr()), GUID::from_u128(0x6f1c7a52_93d4_4b0e_a6c8_2d5e8f10b7a3), PCWSTR(data.as_ptr()));
            if r != HRESULT(0x80070490u32 as i32) { println!("explorer {pid}, percobaan {i}: {r:?} {} ({:?})", r.message(), t.elapsed()); break; }
        }
    }
    std::thread::sleep(std::time::Duration::from_secs(a[2].parse().unwrap()));
}
