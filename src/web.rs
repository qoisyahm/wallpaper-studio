//! WebView2 (Edge bawaan Windows): dipakai galeri dan wallpaper web, dan hanya hidup selama dibutuhkan.
use crate::{kirim, paket::{folder_wallpaper, Paket}, sistem, Aksi};
use serde_json::Value;
use webview2_com::{Microsoft::Web::WebView2::Win32::*, *};
use windows::{core::{Result, *}, Win32::{Foundation::*, UI::WindowsAndMessaging::GetClientRect}};

pub type Env = ICoreWebView2Environment;
pub type Kontrol = ICoreWebView2Controller;

fn teks(p: PWSTR) -> String { take_pwstr(p) }

pub fn minta_env() {
    let o = CoreWebView2EnvironmentOptions::default();
    unsafe { o.set_additional_browser_arguments("--autoplay-policy=no-user-gesture-required --disable-features=msSmartScreenProtection".into()); }
    let o: ICoreWebView2EnvironmentOptions = o.into();
    let h = CreateCoreWebView2EnvironmentCompletedHandler::create(Box::new(|e, env| {
        kirim(match (e, env) { (Ok(()), Some(env)) => Aksi::EnvSiap(env), (e, _) => Aksi::EnvGagal(e.err().map(|e| e.message()).unwrap_or_default()) });
        Ok(())
    }));
    let dir = HSTRING::from(sistem::folder_lokal().join("webview").as_path());
    if let Err(e) = unsafe { CreateCoreWebView2EnvironmentWithOptions(None, &dir, &o, &h) } { kirim(Aksi::EnvGagal(e.message())); }
}
pub fn minta_kontrol(env: &Env, hwnd: HWND) {
    let h = CreateCoreWebView2ControllerCompletedHandler::create(Box::new(move |_, k| { if let Some(k) = k { kirim(Aksi::Kontrol(hwnd, k)); } Ok(()) }));
    unsafe { let _ = env.CreateCoreWebView2Controller(hwnd, &h); }
}
pub fn pas(k: &Kontrol, hwnd: HWND) {
    let mut r = RECT::default();
    unsafe { let _ = GetClientRect(hwnd, &mut r); let _ = k.SetBounds(r); }
}
pub fn js(k: &Kontrol, kode: &str) {
    unsafe { if let Ok(w) = k.CoreWebView2() { let _ = w.ExecuteScript(&HSTRING::from(kode), &ExecuteScriptCompletedHandler::create(Box::new(|_, _| Ok(())))); } }
}

fn dasar(w: &ICoreWebView2) -> Result<()> {
    unsafe {
        let s = w.Settings()?;
        s.SetAreDefaultContextMenusEnabled(false)?;
        s.SetAreDevToolsEnabled(false)?;
        s.SetIsStatusBarEnabled(false)?;
        s.SetIsZoomControlEnabled(false)
    }
}

pub fn galeri(k: &Kontrol, hwnd: HWND) -> Result<()> {
    unsafe {
        let w = k.CoreWebView2()?;
        dasar(&w)?;
        let _ = std::fs::create_dir_all(folder_thumb());
        w.cast::<ICoreWebView2_3>()?.SetVirtualHostNameToFolderMapping(w!("thumb.example"), &HSTRING::from(folder_thumb().as_path()), COREWEBVIEW2_HOST_RESOURCE_ACCESS_KIND_ALLOW)?;
        let mut t = Default::default();
        w.add_WebMessageReceived(&WebMessageReceivedEventHandler::create(Box::new(|_, a| {
            let Some(a) = a else { return Ok(()) };
            let mut p = PWSTR::null();
            a.WebMessageAsJson(&mut p)?;
            let v: Value = serde_json::from_str(&teks(p)).unwrap_or_default();
            // File yang diseret ke galeri dikirim sebagai objek, supaya jalur aslinya didapat.
            let mut berkas = vec![];
            if let Ok(o) = a.cast::<ICoreWebView2WebMessageReceivedEventArgs2>().and_then(|a| a.AdditionalObjects()) {
                let mut n = 0;
                o.Count(&mut n)?;
                for i in 0..n {
                    let mut p = PWSTR::null();
                    if o.GetValueAtIndex(i)?.cast::<ICoreWebView2File>()?.Path(&mut p).is_ok() { berkas.push(teks(p).into()); }
                }
            }
            kirim(if berkas.is_empty() { Aksi::Ui(v) } else { Aksi::Jatuh(berkas) });
            Ok(())
        })), &mut t)?;
        k.cast::<ICoreWebView2Controller2>()?.SetDefaultBackgroundColor(COREWEBVIEW2_COLOR { A: 255, R: 20, G: 20, B: 20 })?;
        pas(k, hwnd);
        w.NavigateToString(&HSTRING::from(include_str!("galeri.html")))
    }
}
pub fn folder_thumb() -> std::path::PathBuf { sistem::folder_lokal().join("thumb") }
pub fn kirim_ui(k: &Kontrol, v: &Value) {
    unsafe { if let Ok(w) = k.CoreWebView2() { let _ = w.PostWebMessageAsJson(&HSTRING::from(v.to_string())); } }
}

/// Jembatan untuk halaman wallpaper: kursor, suara, dan API Wallpaper Engine.
const JEMBATAN: &str = r#"(()=>{if(window!==top)return;const A=[];
window.wallpaperRegisterAudioListener=f=>{A.push(f);chrome.webview.postMessage('audio')};
window.__studio={audio(d){const x=d.concat(d);A.forEach(f=>{try{f(x)}catch(e){}})},
m(t,x,y){const X=x*innerWidth,Y=y*innerHeight,e=document.elementFromPoint(X,Y)||document.body;if(!e)return;const o={bubbles:true,cancelable:true,view:window,clientX:X,clientY:Y};
e.dispatchEvent(new PointerEvent('pointer'+t,o));e.dispatchEvent(new MouseEvent('mouse'+t,o));if(t==='up')e.dispatchEvent(new MouseEvent('click',o))},
p(v){const l=window.wallpaperPropertyListener;l&&l.applyUserProperties&&l.applyUserProperties(v)}}})()"#;

pub fn wallpaper(k: &Kontrol, hwnd: HWND, p: &Paket, prop: &Value) -> Result<()> {
    unsafe {
        let w = k.CoreWebView2()?;
        dasar(&w)?;
        w.Settings()?.SetAreDefaultScriptDialogsEnabled(false)?;
        let mut t = Default::default();
        // Halaman wallpaper tidak dipercaya: satu-satunya pesan yang diterima adalah permintaan data suara.
        w.add_WebMessageReceived(&WebMessageReceivedEventHandler::create(Box::new(move |_, a| {
            let mut p = PWSTR::null();
            if let Some(a) = a { a.WebMessageAsJson(&mut p)?; if teks(p) == "\"audio\"" { kirim(Aksi::WebSuara(hwnd)); } }
            Ok(())
        })), &mut t)?;
        w.add_NewWindowRequested(&NewWindowRequestedEventHandler::create(Box::new(|_, a| { if let Some(a) = a { a.SetHandled(true)?; } Ok(()) })), &mut t)?;
        let sifat = format!("window.__studio&&__studio.p({prop})");
        w.add_NavigationCompleted(&NavigationCompletedEventHandler::create(Box::new(move |w, _| {
            if let Some(w) = w { w.ExecuteScript(&HSTRING::from(sifat.as_str()), &ExecuteScriptCompletedHandler::create(Box::new(|_, _| Ok(()))))?; }
            Ok(())
        })), &mut t)?;
        w.AddScriptToExecuteOnDocumentCreated(&HSTRING::from(JEMBATAN), &AddScriptToExecuteOnDocumentCreatedCompletedHandler::create(Box::new(|_, _| Ok(()))))?;
        k.cast::<ICoreWebView2Controller2>()?.SetDefaultBackgroundColor(COREWEBVIEW2_COLOR { A: 255, R: 0, G: 0, B: 0 })?;
        pas(k, hwnd);
        let web = p.web.clone().unwrap_or_default();
        let url = if web.starts_with("http") { web } else {
            // Hanya folder milik wallpaper ini yang bisa dibaca halamannya.
            let (f, sisa) = web.split_once('/').unwrap_or((".", &web));
            w.cast::<ICoreWebView2_3>()?.SetVirtualHostNameToFolderMapping(w!("wallpaper.example"), &HSTRING::from(folder_wallpaper().join(f).as_path()), COREWEBVIEW2_HOST_RESOURCE_ACCESS_KIND_DENY_CORS)?;
            format!("https://wallpaper.example/{}", sisa.replace('%', "%25").replace('#', "%23").replace('?', "%3F"))
        };
        w.Navigate(&HSTRING::from(url))
    }
}

/// Setelan bawaan dari project.json Wallpaper Engine, kalau ada.
pub fn sifat(p: &Paket) -> Value {
    let Some((f, _)) = p.web.as_ref().filter(|w| !w.starts_with("http")).and_then(|w| w.split_once('/')) else { return Value::Null };
    std::fs::read_to_string(folder_wallpaper().join(f).join("project.json")).ok()
        .and_then(|s| serde_json::from_str::<Value>(s.trim_start_matches('\u{feff}')).ok()).map(|v| v["general"]["properties"].clone()).unwrap_or_default()
}

pub fn bisu(k: &Kontrol, bisu: bool) { unsafe { if let Ok(w) = k.CoreWebView2().and_then(|w| w.cast::<ICoreWebView2_8>()) { let _ = w.SetIsMuted(bisu); } } }

/// Bekukan halaman. Kalau tertutup jendela lain, prosesnya ditidurkan total.
pub fn jeda(k: &Kontrol, jeda: bool, tertutup: bool) {
    unsafe {
        let Ok(w) = k.CoreWebView2() else { return };
        if jeda && tertutup {
            let _ = k.SetIsVisible(false);
            if let Ok(w) = w.cast::<ICoreWebView2_3>() { let _ = w.TrySuspend(&TrySuspendCompletedHandler::create(Box::new(|_, _| Ok(())))); }
            return;
        }
        let _ = k.SetIsVisible(true);
        let _ = w.CallDevToolsProtocolMethod(w!("Page.setWebLifecycleState"), &HSTRING::from(format!("{{\"state\":\"{}\"}}", if jeda { "frozen" } else { "active" })),
            &CallDevToolsProtocolMethodCompletedHandler::create(Box::new(|_, _| Ok(()))));
    }
}
