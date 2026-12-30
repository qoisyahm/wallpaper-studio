//! Keadaan aplikasi: layar, wallpaper yang dimuat, aturan putar, dan playlist.
use crate::{audio::{self, Perekam}, cfg::Cfg, desktop, kirim, paket::{self, Paket}, render::{Bidang, Gpu, Kertas, Momen, Rantai, TeksGpu}, sistem, teks, web, Aksi, *};
use serde_json::json;
use std::{collections::HashMap, time::{Duration, Instant}};
use windows::{core::*, Win32::{Foundation::*, Graphics::{Direct3D11::ID3D11ShaderResourceView, Gdi::{CreateSolidBrush, MonitorFromPoint, GetMonitorInfoW, MONITORINFO, MONITOR_DEFAULTTOPRIMARY, ScreenToClient}}, UI::{HiDpi::*, Input::KeyboardAndMouse::*, Shell::*, WindowsAndMessaging::*}}};

pub const TRANSISI: [&str; 25] = ["memudar", "mozaik", "larut", "geser_datar", "geser_tegak", "usap_datar", "usap_tegak", "awan", "kertas", "lingkaran", "resleting", "pintu",
    "garis", "zoom", "meleleh", "piksel", "bata", "hitam", "jarum", "pusaran", "crt", "lubang", "kaca", "kuas", "es"];

#[derive(PartialEq, Clone, Copy)]
pub enum Tempat { Desktop, Jendela, Saver }
/// Tingkat putar, makin besar makin berhenti.
const JALAN: u8 = 0; const BISU: u8 = 1; const JEDA: u8 = 2; const HENTI: u8 = 3;
fn tingkat(s: &str) -> u8 { match s { "bisu" => BISU, "jeda" => JEDA, "henti" => HENTI, _ => JALAN } }

#[derive(Clone, PartialEq, Debug)]
pub struct Rencana { pub kunci: String, penuh: RECT, kerja: RECT, bidang: Bidang }

pub struct Layar {
    pub hwnd: HWND, pub tempat: Tempat, pub r: Rencana, pub id: String, rantai: Rantai, teks: TeksGpu, isi: Option<Vec<String>>,
    trans: Option<(ID3D11ShaderResourceView, u32, Instant)>, pub web: Option<web::Kontrol>, web_minta: bool, suara: bool, tutup: Option<HWND>, tingkat: u8, web_tingkat: Option<(u8, bool)>, gambar_ulang: bool, bunyi: bool,
}

pub struct App {
    pub utama: HWND, pub ikon: HICON, pub gpu: Gpu, pub kertas: HashMap<String, Kertas>, pub layar: Vec<Layar>, pub cfg: Cfg, pub daftar: Vec<Paket>,
    pub galeri: Option<HWND>, pub galeri_web: Option<web::Kontrol>, pub ui_siap: bool, pub env: Option<web::Env>, env_minta: bool,
    pub jeda: bool, pub henti: bool, pub bisu: bool, kunci: bool, mati: bool, pub saver: bool, pub selalu: bool, dilepas: bool, tingkat: u8,
    detik: f64, lalu: Instant, coba_lagi: Option<Instant>, ditunda: Vec<HWND>,
    perekam: Option<Perekam>, media: Option<sistem::Media>, info: teks::Info, cpu: sistem::Cpu, info_waktu: u16, tetikus: [f32; 2], klik: bool,
    hotkey: Vec<String>, hotkey_lama: Option<serde_json::Value>, audio_lain: Vec<u32>, proses: HashMap<u32, String>, proses_waktu: Option<Instant>,
    main_mulai: Instant, main_kelompok: Option<usize>, tray_ada: bool, ikon_lama: (u8, bool), bilah: crate::bilah::Bilah, pub thumb_kotor: Option<(String, Instant)>, pub titipan: Vec<String>, pub bingkai_video: std::cell::RefCell<Option<(String, Vec<u8>, i32, i32)>>,
}

pub fn pesan(induk: Option<HWND>, s: &str, gaya: MESSAGEBOX_STYLE) -> MESSAGEBOX_RESULT {
    unsafe { MessageBoxW(induk.unwrap_or_default(), &HSTRING::from(s), w!("Wallpaper Studio"), gaya) }
}

/// Ikon yang ditanam build.rs.
pub fn muat_ikon() -> HICON {
    unsafe { windows::Win32::System::LibraryLoader::GetModuleHandleW(None).and_then(|h| LoadIconW(HINSTANCE(h.0), PCWSTR(1 as _))).unwrap_or_default() }
}

pub fn catat(s: &str) { let _ = std::fs::write(paket::akar().join("error.log"), format!("{s}\n")); }
fn menit(s: &str) -> u32 { s.split_once(':').and_then(|(a, b)| Some(a.parse::<u32>().ok()? * 60 + b.parse::<u32>().ok()?)).unwrap_or(0) }
fn acak(n: usize) -> usize {
    use std::hash::{BuildHasher, Hasher};
    if n == 0 { 0 } else { std::collections::hash_map::RandomState::new().build_hasher().finish() as usize % n }
}

impl App {
    pub fn baru(utama: HWND, ikon: HICON, saver: bool) -> Result<App> {
        let mut cfg = Cfg::muat();
        cfg.baca_saja = saver;
        let k = Instant::now();
        Ok(App { utama, ikon, gpu: Gpu::baru()?, kertas: HashMap::new(), layar: vec![], cfg, daftar: paket::daftar(), galeri: None, galeri_web: None, ui_siap: false,
            env: None, env_minta: false, jeda: false, henti: false, bisu: false, kunci: false, mati: false, saver, selalu: false, dilepas: false, tingkat: JALAN,
            detik: 0., lalu: k, coba_lagi: None, ditunda: vec![], perekam: None, media: None, info: Default::default(), cpu: Default::default(), info_waktu: 99, tetikus: [0.; 2], klik: false,
            hotkey: vec![], hotkey_lama: None, audio_lain: vec![], proses: HashMap::new(), proses_waktu: None, main_mulai: k, main_kelompok: None, tray_ada: false,
            ikon_lama: (255, false), bilah: crate::bilah::Bilah::baru(), thumb_kotor: None, titipan: vec![], bingkai_video: Default::default() })
    }

    pub fn mulai(&mut self) {
        if !self.saver && self.cfg.b("/playlist/nyala") {
            if self.cfg.b("/playlist/dari_awal") { if let Some(id) = self.main_daftar().first().cloned() { self.aktifkan(&id); } }
            else if self.cfg.s("/playlist/waktu") == "login" { self.main_maju(); }
        }
        self.terapkan(false);
    }

    fn rencana(&self) -> Vec<Rencana> {
        let m = desktop::monitor();
        let rentang = self.cfg.s("/tampilan/mode") == "rentang";
        let u = m.iter().fold(None, |a: Option<RECT>, b| Some(a.map_or(b.penuh, |a| RECT { left: a.left.min(b.penuh.left), top: a.top.min(b.penuh.top), right: a.right.max(b.penuh.right), bottom: a.bottom.max(b.penuh.bottom) }))).unwrap_or_default();
        let mut v = vec![];
        for m in m {
            let b = &self.cfg.v["tampilan"]["bagi"][&m.nama];
            let n = if rentang { 1 } else { b["n"].as_i64().unwrap_or(1).clamp(1, 6) as i32 };
            let tegak = b["arah"] == "atas_bawah";
            let (w, h) = (m.penuh.right - m.penuh.left, m.penuh.bottom - m.penuh.top);
            for i in 0..n {
                let p = if tegak { RECT { top: m.penuh.top + h * i / n, bottom: m.penuh.top + h * (i + 1) / n, ..m.penuh } }
                    else { RECT { left: m.penuh.left + w * i / n, right: m.penuh.left + w * (i + 1) / n, ..m.penuh } };
                let bidang = if rentang { Bidang { asal: [(p.left - u.left) as f32, (p.top - u.top) as f32], res: [(u.right - u.left) as f32, (u.bottom - u.top) as f32] } }
                    else { Bidang { asal: [0.; 2], res: [(p.right - p.left) as f32, (p.bottom - p.top) as f32] } };
                v.push(Rencana { kunci: if n > 1 { format!("{}#{}", m.nama, i + 1) } else { m.nama.clone() }, penuh: p, kerja: m.kerja, bidang });
            }
        }
        v
    }
    pub fn id_untuk(&self, kunci: &str) -> String {
        let t = &self.cfg.v["tampilan"];
        let id = (t["mode"] == "per").then(|| t["monitor"][kunci].as_str()).flatten().or(t["aktif"].as_str()).unwrap_or("");
        let id = if self.saver { self.cfg.v["saver"]["id"].as_str().unwrap_or(id) } else { id };
        if self.daftar.iter().any(|p| p.id == id) { id.into() } else { String::new() }
    }
    pub fn aktifkan(&mut self, id: &str) { self.cfg.atur(&["tampilan".into(), "aktif".into()], json!(id)); }

    fn buat_layar(&self, tempat: Tempat, r: Rencana, id: String) -> Option<Layar> {
        let (w, h) = (r.penuh.right - r.penuh.left, r.penuh.bottom - r.penuh.top);
        let hwnd = unsafe { match tempat {
            Tempat::Desktop => desktop::pasang(KELAS_LAYAR, &r.penuh)?,
            Tempat::Saver => {
                let h = CreateWindowExW(WS_EX_TOPMOST | WS_EX_TOOLWINDOW, KELAS_SAVER, w!("Wallpaper Studio"), WS_POPUP | WS_VISIBLE, r.penuh.left, r.penuh.top, w, h, None, None, None, None).ok()?;
                let _ = SetForegroundWindow(h);
                h
            }
            Tempat::Jendela => {
                let gaya = WS_OVERLAPPED | WS_CAPTION | WS_SYSMENU | WS_MINIMIZEBOX;
                let mut k = RECT { right: w, bottom: h, ..Default::default() };
                let _ = AdjustWindowRectExForDpi(&mut k, gaya, false, WINDOW_EX_STYLE(0), GetDpiForSystem());
                CreateWindowExW(WINDOW_EX_STYLE(0), KELAS_JENDELA, w!("Pratinjau wallpaper"), gaya | WS_VISIBLE, CW_USEDEFAULT, CW_USEDEFAULT, k.right - k.left, k.bottom - k.top, None, None, None, None).ok()?
            }
        } };
        let s = self.cfg.f("/umum/skala").clamp(0.25, 1.) as f32;
        let rantai = self.gpu.rantai(hwnd, ((w as f32 * s) as i32).max(1), ((h as f32 * s) as i32).max(1)).inspect_err(|_| unsafe { let _ = DestroyWindow(hwnd); }).ok()?;
        // Bidang ikut diskalakan, supaya teks dan ukuran efek tetap proporsional.
        let (sx, sy) = (rantai.w as f32 / w as f32, rantai.h as f32 / h as f32);
        let mut r2 = r;
        r2.bidang = Bidang { asal: [(r2.bidang.asal[0] * sx).round(), (r2.bidang.asal[1] * sy).round()], res: [r2.bidang.res[0] * sx, r2.bidang.res[1] * sy] };
        Some(Layar { hwnd, tempat, r: r2, id, rantai, teks: Default::default(), isi: None, trans: None, web: None, web_minta: false, suara: false, tutup: None, tingkat: JALAN, web_tingkat: None, gambar_ulang: true, bunyi: false })
    }
    fn buang_layar(&mut self, pilih: impl Fn(&Layar) -> bool) {
        let (buang, sisa) = std::mem::take(&mut self.layar).into_iter().partition(|l| pilih(l));
        self.layar = sisa;
        for l in Vec::<Layar>::from(buang) {
            if let Some(w) = &l.web { unsafe { let _ = w.Close(); } }
            let h = l.hwnd;
            drop(l);
            unsafe { let _ = DestroyWindow(h); }
        }
    }

    /// Samakan keadaan dengan pengaturan. Aman dipanggil kapan saja; hanya mengerjakan yang berubah.
    pub fn terapkan(&mut self, animasi: bool) {
        let tempat = if self.saver { Tempat::Saver } else { Tempat::Desktop };
        let rencana = self.rencana();
        let skala = self.cfg.f("/umum/skala").clamp(0.25, 1.) as f32;
        let lama: Vec<_> = self.layar.iter().filter(|l| l.tempat == tempat).map(|l| (l.r.kunci.clone(), l.r.penuh, l.rantai.w)).collect();
        let mau: Vec<_> = rencana.iter().map(|r| (r.kunci.clone(), r.penuh, (((r.penuh.right - r.penuh.left) as f32 * skala) as i32).max(1))).collect();
        let bidang_beda = self.layar.iter().filter(|l| l.tempat == tempat).zip(&rencana).any(|(l, r)| (l.r.bidang.res[0] / skala - r.bidang.res[0]).abs() > 2.);
        if self.dilepas { self.buang_layar(|l| l.tempat == tempat); }
        else if lama != mau || bidang_beda || lama.is_empty() {
            self.buang_layar(|l| l.tempat == tempat);
            for r in rencana { let id = self.id_untuk(&r.kunci); if let Some(l) = self.buat_layar(tempat, r, id) { self.layar.push(l); } }
            // Explorer kadang belum siap (baru login / baru restart).
            self.coba_lagi = (!self.layar.iter().any(|l| l.tempat == tempat)).then(|| Instant::now() + Duration::from_secs(2));
        }
        for i in 0..self.layar.len() {
            let l = &self.layar[i];
            let id = if l.tempat == Tempat::Jendela { l.id.clone() } else { self.id_untuk(&l.r.kunci) };
            if id == l.id && self.daftar.iter().any(|p| p.id == id) { continue; }
            let id = if self.daftar.iter().any(|p| p.id == id) { id } else { String::new() };
            let nama = self.cfg.s("/playlist/transisi").to_string();
            let jenis = if nama == "acak" { acak(TRANSISI.len()) as u32 + 1 } else { TRANSISI.iter().position(|t| *t == nama).map_or(0, |i| i as u32 + 1) };
            let web_baru = self.daftar.iter().any(|p| p.id == id && p.web.is_some());
            let beku = (animasi && jenis > 0 && l.web.is_none() && !web_baru && l.tingkat < JEDA).then(|| self.kertas.get(&l.id)).flatten()
                .and_then(|k| self.gpu.beku(k, &l.teks, l.r.bidang, l.rantai.w, l.rantai.h, &self.momen()).ok()).map(|(_, srv)| (srv, jenis, Instant::now()));
            let l = &mut self.layar[i];
            if let Some(w) = l.web.take() { unsafe { let _ = w.Close(); } }
            (l.id, l.isi, l.trans, l.web_minta, l.suara, l.web_tingkat) = (id, None, beku, false, false, None);
        }
        self.muat_kertas();
        for l in &mut self.layar { l.gambar_ulang = true; }
        if self.layar.iter().any(|l| l.web.is_none() && !l.web_minta && self.kertas.get(&l.id).is_some_and(|k| k.paket.web.is_some())) { self.minta_web(); }
        self.setelan_sistem();
        self.periksa();
    }

    fn muat_kertas(&mut self) {
        let pakai: Vec<String> = self.layar.iter().map(|l| l.id.clone()).collect();
        self.kertas.retain(|id, _| pakai.contains(id));
        let (w, h) = self.layar.iter().map(|l| (l.rantai.w.max(l.r.bidang.res[0] as i32), l.rantai.h.max(l.r.bidang.res[1] as i32))).max().unwrap_or((1920, 1080));
        let ulang = !self.video_berurutan();
        for id in pakai {
            let prop = self.cfg.prop(&id);
            if let Some(k) = self.kertas.get_mut(&id) { self.gpu.atur_prop(k, prop); continue; }
            let Some(p) = self.daftar.iter().find(|p| p.id == id).cloned() else { continue };
            let hasil = self.gpu.siapkan(&p, &paket::folder_wallpaper(), prop, w, h).and_then(|mut k| self.gpu.buka_video(&mut k, self.utama, ulang).map(|_| k));
            match hasil {
                Ok(k) => { self.kertas.insert(id, k); }
                Err(e) => {
                    self.kabari(&format!("{} tidak bisa dipakai. {e}", p.nama));
                    if id.is_empty() { continue; }
                    // Balik ke bawaan supaya desktop tidak kosong.
                    for l in self.layar.iter_mut().filter(|l| l.id == id) { l.id.clear(); l.trans = None; }
                    if !self.kertas.contains_key("") { if let Ok(k) = self.gpu.siapkan(&self.daftar[0], &paket::folder_wallpaper(), self.cfg.prop(""), w, h) { self.kertas.insert(String::new(), k); } }
                }
            }
        }
        for l in &mut self.layar { l.isi = None; }
        self.info_waktu = 99;
    }
    fn video_berurutan(&self) -> bool { self.cfg.b("/playlist/nyala") && self.cfg.b("/playlist/akhir_video") && self.main_daftar().len() > 1 }

    fn minta_web(&mut self) {
        let Some(env) = &self.env else {
            if !self.env_minta { self.env_minta = true; web::minta_env(); }
            return;
        };
        for l in &mut self.layar {
            if l.web.is_none() && !l.web_minta && self.kertas.get(&l.id).is_some_and(|k| k.paket.web.is_some()) { l.web_minta = true; web::minta_kontrol(env, l.hwnd); }
        }
        if let Some(g) = self.galeri { if self.galeri_web.is_none() && !self.ditunda.contains(&g) { self.ditunda.push(g); web::minta_kontrol(env, g); } }
    }

    /// Hotkey, tray, ikon desktop, prioritas, dan thread pembantu.
    fn setelan_sistem(&mut self) {
        let k = |f: fn(&Kertas) -> bool| self.kertas.values().any(f);
        let punya = |s: &'static str| self.kertas.values().any(|k| k.paket.teks().any(|t| t.isi.contains(s)));
        let suara = self.layar.iter().any(|l| l.suara) || k(|k| k.prop.perlu_suara() || k.paket.bersuara());
        let media = punya("{lagu}") || punya("{artis}");
        if suara != self.perekam.is_some() { self.perekam = suara.then(Perekam::mulai); }
        if media != self.media.is_some() { self.media = media.then(sistem::Media::mulai); }
        if self.saver { return; }
        let h = self.cfg.v["hotkey"].clone();
        if self.hotkey_lama.as_ref() != Some(&h) {
            for i in 0..self.hotkey.len() { unsafe { let _ = UnregisterHotKey(self.utama, i as i32 + 1); } }
            self.hotkey = h.as_object().map(|o| o.keys().cloned().collect()).unwrap_or_default();
            let mut gagal = vec![];
            for (i, a) in self.hotkey.iter().enumerate() {
                let t = h[a].as_str().unwrap_or("");
                if !sistem::urai_hotkey(t).is_some_and(|(m, vk)| unsafe { RegisterHotKey(self.utama, i as i32 + 1, m, vk).is_ok() }) { gagal.push(t.to_string()); }
            }
            self.hotkey_lama = Some(h);
            if !gagal.is_empty() { self.kabari(&format!("Hotkey {} sudah dipakai aplikasi lain atau tidak valid.", gagal.join(", "))); }
        }
        let tray = self.cfg.b("/umum/tray");
        if tray != self.tray_ada { self.tray(if tray { NIM_ADD } else { NIM_DELETE }); self.tray_ada = tray; }
        let ikon = ((self.cfg.f("/ikon/opasitas").clamp(0., 100.) * 2.55).round() as u8, self.cfg.b("/ikon/sembunyi"));
        if ikon != self.ikon_lama { desktop::ikon(ikon.0, ikon.1 || sistem::ikon_dimatikan()); self.ikon_lama = ikon; }
        self.bilah.atur(self.cfg.b("/bilah/bening"), self.cfg.b("/bilah/sembunyi"));
        sistem::prioritas(self.cfg.s("/umum/prioritas") == "rendah");
    }
    fn tray(&self, aksi: NOTIFY_ICON_MESSAGE) {
        let mut d = NOTIFYICONDATAW { cbSize: size_of::<NOTIFYICONDATAW>() as u32, hWnd: self.utama, uID: 1, uFlags: NIF_ICON | NIF_MESSAGE | NIF_TIP,
            uCallbackMessage: WM_TRAY, hIcon: self.ikon, ..Default::default() };
        for (a, b) in d.szTip.iter_mut().zip("Wallpaper Studio".encode_utf16()) { *a = b; }
        unsafe { let _ = Shell_NotifyIconW(aksi, &d); }
    }

    fn cocok_aturan(&self, a: &serde_json::Value, fg: HWND) -> bool {
        let nama = a["app"].as_str().unwrap_or("").to_lowercase();
        if nama.is_empty() { return false; }
        let sama = |p: &u32| self.proses.get(p).is_some_and(|n| *n == nama || n.strip_suffix(".exe") == Some(&nama));
        let depan = || !fg.is_invalid() && sama(&sistem::pid(fg));
        match a["kondisi"].as_str().unwrap_or("") {
            "jalan" => self.proses.values().any(|n| *n == nama || n.strip_suffix(".exe") == Some(&nama)),
            "fokus" => depan(),
            "maksimal" => depan() && unsafe { IsZoomed(fg).as_bool() },
            "penuh" => depan() && desktop::monitor().iter().any(|m| desktop::layar_penuh(fg, &m.penuh)),
            "suara" => self.audio_lain.iter().any(sama),
            _ => false,
        }
    }

    /// Dipanggil tiap 400 ms: aturan putar, playlist, dan simpan pengaturan.
    pub fn periksa(&mut self) {
        if self.coba_lagi.is_some_and(|t| Instant::now() >= t) { self.coba_lagi = None; self.terapkan(false); return; }
        self.cfg.simpan(false);
        if self.thumb_kotor.as_ref().is_some_and(|t| t.1.elapsed() > Duration::from_millis(600)) { 
            let (id, _) = self.thumb_kotor.take().unwrap();
            // Video yang baru dibuka belum tentu punya frame; coba lagi sebentar lagi.
            if self.kertas.get(&id).is_some_and(|k| k.video.as_ref().is_some_and(|v| v.srv.is_none())) && self.tingkat < JEDA { self.thumb_kotor = Some((id, Instant::now())); }
            else { self.thumb(&id, true); self.kirim_keadaan(); }
        }
        let fg = unsafe { GetForegroundWindow() };
        let aturan = self.cfg.v["aturan"].as_array().cloned().unwrap_or_default();
        let lain = tingkat(self.cfg.s("/putar/audio_lain"));
        if self.proses_waktu.is_none_or(|t| t.elapsed() > Duration::from_millis(1500)) && (!aturan.is_empty() || lain > 0) {
            self.proses_waktu = Some(Instant::now());
            if !aturan.is_empty() { self.proses = sistem::proses(); }
            // Suara dari Wallpaper Studio sendiri dan WebView-nya tidak dihitung.
            let anak = if self.layar.iter().any(|l| l.web.is_some()) { self.env.as_ref().map(web_pid).unwrap_or_default() } else { vec![] };
            self.audio_lain = audio::yang_bersuara().into_iter().filter(|p| *p != 0 && *p != std::process::id() && !anak.contains(p)).collect();
        }
        let mut t = if self.henti { HENTI } else if self.jeda { JEDA } else { JALAN };
        if !self.saver {
            if self.mati || self.kunci { t = t.max(tingkat(self.cfg.s("/putar/tidur"))).max(if self.kunci || self.mati { JEDA } else { JALAN }); }
            if !desktop::milik_shell(fg) && sistem::pid(fg) != std::process::id() { t = t.max(tingkat(self.cfg.s("/putar/fokus"))); }
            if tingkat(self.cfg.s("/putar/baterai")) > 0 && sistem::baterai().0 { t = t.max(tingkat(self.cfg.s("/putar/baterai"))); }
            if lain > 0 && !self.audio_lain.is_empty() { t = t.max(lain); }
            for a in &aturan { if self.cocok_aturan(a, fg) { t = t.max(tingkat(a["aksi"].as_str().unwrap_or("jeda"))); } }
        }
        let area: Vec<RECT> = self.layar.iter().filter(|l| l.tempat == Tempat::Desktop).map(|l| l.r.kerja).collect();
        let mut tutup: Vec<Option<HWND>> = self.layar.iter().filter(|l| l.tempat == Tempat::Desktop).map(|l| l.tutup).collect();
        if !self.mati && !self.kunci { desktop::cari_penutup(&area, &mut tutup); }
        if self.selalu { tutup.fill(None); }
        let (maksimal, penuh) = (tingkat(self.cfg.s("/putar/maksimal")), tingkat(self.cfg.s("/putar/penuh")));
        let mut j = 0;
        for l in &mut self.layar {
            if l.tempat != Tempat::Desktop { l.tingkat = JALAN; continue; }
            l.tutup = tutup[j];
            j += 1;
            l.tingkat = t.max(l.tutup.map_or(JALAN, |h| if desktop::layar_penuh(h, &l.r.penuh) { penuh } else { maksimal }));
        }
        let desk = || self.layar.iter().filter(|l| l.tempat == Tempat::Desktop).map(|l| l.tingkat);
        self.tingkat = if self.dilepas { t } else { t.max(desk().min().unwrap_or(JALAN)) };
        // Henti = bebaskan GPU dan memori, desktop kembali ke gambar Windows biasa.
        if !self.saver && (self.tingkat == HENTI) != self.dilepas { self.dilepas = !self.dilepas; self.terapkan(false); return; }
        let bisu = self.bisu || !self.cfg.b("/audio/nyala") || desk().any(|t| t == BISU);
        let volume = (self.cfg.f("/audio/volume") / 100.).clamp(0., 1.) as f32;
        let ulang = !self.video_berurutan();
        for (id, k) in &mut self.kertas {
            let milik = self.layar.iter().filter(|l| l.id == *id);
            let layar_bisu = milik.clone().filter(|l| l.tempat == Tempat::Desktop).all(|l| self.cfg.v["tampilan"]["bisu"][l.r.kunci.split('#').next().unwrap()] == true) && milik.clone().any(|l| l.tempat == Tempat::Desktop);
            let jalan = milik.clone().any(|l| l.tingkat < JEDA);
            if let Some(v) = &mut k.video { v.atur(k.prop.laju.max(0.1), k.prop.volume * volume, bisu || layar_bisu || self.saver, ulang); v.jalankan(jalan && k.prop.laju > 0.); }
        }
        for l in &mut self.layar {
            let Some(w) = &l.web else { continue };
            let kini = (if l.tingkat >= JEDA { JEDA } else { JALAN }, l.tutup.is_some());
            if l.web_tingkat != Some(kini) { web::jeda(w, kini.0 == JEDA, kini.1); l.web_tingkat = Some(kini); }
            let v = self.kertas.get(&l.id).map_or(1., |k| k.prop.volume);
            web::bisu(w, bisu || self.saver || v * volume == 0. || self.cfg.v["tampilan"]["bisu"][l.r.kunci.split('#').next().unwrap()] == true);
        }
        if !self.saver { self.main_cek(); }
    }

    fn momen(&self) -> Momen { Momen { detik: self.detik, tetikus: self.tetikus, spektrum: self.spektrum() } }
    fn spektrum(&self) -> [f32; 64] {
        let g = (self.cfg.f("/audio/peka") / 100.) as f32;
        self.perekam.as_ref().map_or([0.; 64], |p| p.pita().map(|v| (v * g).min(1.5)))
    }

    pub fn isi_teks(&self, k: &Kertas) -> Vec<String> { let w = teks::sekarang(); k.paket.teks().map(|t| teks::isi(&t.isi, &w, &self.info)).collect() }

    pub fn bingkai(&mut self) {
        let kini = Instant::now();
        let dt = kini.duration_since(self.lalu).as_secs_f64().min(0.5);
        self.lalu = kini;
        if self.dilepas { return; }
        let aktif = self.layar.iter().any(|l| l.tingkat < JEDA);
        if aktif { self.detik += dt; }

        // Isi teks cukup dicek sekali per detik.
        let w = teks::sekarang();
        let cek_teks = w.wSecond != self.info_waktu;
        if cek_teks {
            self.info_waktu = w.wSecond;
            (self.info.jam24, self.info.indonesia) = (self.cfg.b("/umum/jam24"), self.cfg.s("/umum/bahasa") == "id");
            if let Some(m) = &self.media { (self.info.lagu, self.info.artis) = m.baca(); }
            if self.kertas.values().any(|k| k.paket.teks().any(|t| ["{cpu}", "{ram}", "{baterai}"].iter().any(|s| t.isi.contains(s)))) {
                (self.info.cpu, self.info.ram, self.info.baterai) = (self.cpu.persen(), sistem::ram(), sistem::baterai().1);
            }
        }
        if aktif { self.baca_tetikus(); }
        let m = self.momen();
        let bunyi = m.spektrum.iter().any(|v| *v > 0.003);
        let mut gagal = None;
        let mut baru: Vec<String> = vec![];
        for (id, k) in &mut self.kertas { if let Some(v) = &mut k.video { if v.frame(&self.gpu.dev) { baru.push(id.clone()); } } }
        for i in 0..self.layar.len() {
            let Some(k) = self.kertas.get(&self.layar[i].id) else { continue };
            if k.paket.web.is_some() {
                let l = &self.layar[i];
                if let (Some(web), true) = (&l.web, l.tingkat < JEDA && l.suara) { web::js(web, &format!("window.__studio&&__studio.audio({:?})", m.spektrum.map(|v| (v * 100.).round() / 100.))); }
                continue;
            }
            let mut ganti = std::mem::take(&mut self.layar[i].gambar_ulang);
            if cek_teks || self.layar[i].isi.is_none() {
                let isi = self.isi_teks(k);
                if self.layar[i].isi.as_ref() != Some(&isi) {
                    let b = self.layar[i].r.bidang;
                    self.layar[i].teks = self.gpu.buat_teks(k, &isi, b.res[0].round() as i32, b.res[1].round() as i32);
                    self.layar[i].isi = Some(isi);
                    ganti = true;
                }
            }
            let l = &mut self.layar[i];
            let durasi = self.cfg.f("/playlist/durasi").clamp(0.1, 10.) as f32;
            if l.trans.as_ref().is_some_and(|t| t.2.elapsed().as_secs_f32() >= durasi) { l.trans = None; ganti = true; }
            // Video dan wallpaper diam hanya digambar kalau ada yang berubah. Gelombang suara digambar sekali lagi setelah hening.
            let hidup = l.trans.is_some() || !k.diam() || baru.contains(&l.id) || k.paket.bersuara() && (bunyi || l.bunyi);
            let terlihat = l.tutup.is_none() && l.tingkat < JEDA;
            if !(ganti || terlihat && hidup) { continue; }
            l.bunyi = bunyi;
            let trans = l.trans.as_ref().map(|t| (&t.0, t.1, t.2.elapsed().as_secs_f32() / durasi));
            if let Err(e) = self.gpu.tampil(&l.rantai, l.r.bidang, k, &l.teks, &m, trans) { gagal = Some(e); }
        }
        if let Some(e) = gagal { catat(&format!("GPU diulang: {}", e.message())); self.gpu_ulang(); }
    }

    fn baca_tetikus(&mut self) {
        let web = self.layar.iter().any(|l| l.web.is_some());
        if !web && !self.kertas.values().any(|k| k.prop.paralaks > 0. || k.prop.fx[7][0] > 0. || k.paket.shader.as_ref().is_some_and(|s| s.contains("tetikus"))) { return; }
        unsafe {
            let mut p = POINT::default();
            if GetCursorPos(&mut p).is_err() { return; }
            let mut i = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
            let _ = GetMonitorInfoW(MonitorFromPoint(p, MONITOR_DEFAULTTOPRIMARY), &mut i);
            let r = i.rcMonitor;
            let t = [(p.x - r.left) as f32 / (r.right - r.left).max(1) as f32 * 2. - 1., (p.y - r.top) as f32 / (r.bottom - r.top).max(1) as f32 * 2. - 1.];
            let lama = self.tetikus;
            for (a, b) in self.tetikus.iter_mut().zip(t) { *a += (b - *a) * 0.15; }
            if !web { return; }
            // Jendela wallpaper ada di belakang ikon, jadi gerakan dan klik diteruskan ke halaman secara manual.
            let atas = GetAncestor(WindowFromPoint(p), GA_ROOT);
            if !desktop::milik_shell(atas) { return; }
            let klik = GetAsyncKeyState(VK_LBUTTON.0 as i32) < 0;
            for l in self.layar.iter().filter(|l| l.tingkat < JEDA) {
                let Some(w) = &l.web else { continue };
                let mut c = p;
                let _ = ScreenToClient(l.hwnd, &mut c);
                let (x, y) = (c.x as f32 / (l.r.penuh.right - l.r.penuh.left) as f32, c.y as f32 / (l.r.penuh.bottom - l.r.penuh.top) as f32);
                if !(0. ..1.).contains(&x) || !(0. ..1.).contains(&y) { continue; }
                if lama != self.tetikus { web::js(w, &format!("window.__studio&&__studio.m('move',{x},{y})")); }
                if klik != self.klik { web::js(w, &format!("window.__studio&&__studio.m('{}',{x},{y})", if klik { "down" } else { "up" })); }
            }
            self.klik = klik;
        }
    }

    fn gpu_ulang(&mut self) {
        self.buang_layar(|_| true);
        self.kertas.clear();
        match Gpu::baru() { Ok(g) => { self.gpu = g; self.terapkan(false); } Err(_) => self.coba_lagi = Some(Instant::now() + Duration::from_secs(2)) }
    }

    pub fn sela(&self) -> Duration {
        if self.dilepas || self.layar.iter().all(|l| l.tingkat >= JEDA || l.tutup.is_some()) { return Duration::from_millis(400); }
        Duration::from_secs(1) / self.cfg.f("/umum/fps").clamp(5., 240.) as u32
    }
    pub fn tidur(&self) -> bool { !self.saver && (self.kunci || self.mati) }

    // ---- Playlist ----
    fn main_malam(&self) -> bool {
        if self.cfg.s("/playlist/sumber") == "tema" { return !sistem::tema_terang(); }
        let w = teks::sekarang();
        let k = w.wHour as u32 * 60 + w.wMinute as u32;
        let (pagi, sore) = (menit(self.cfg.s("/playlist/pagi")), menit(self.cfg.s("/playlist/sore")));
        if pagi <= sore { k < pagi || k >= sore } else { k >= sore && k < pagi }
    }
    fn main_daftar(&self) -> Vec<String> {
        let malam = self.cfg.s("/playlist/waktu") == "siangmalam" && self.main_malam();
        self.cfg.daftar(if malam { "/playlist/malam" } else { "/playlist/item" }).into_iter().filter(|id| self.daftar.iter().any(|p| p.id == *id)).collect()
    }
    pub fn main_maju(&mut self) {
        let d = self.main_daftar();
        // Tanpa playlist, "berikutnya" berputar di seluruh galeri.
        let d = if d.is_empty() { self.daftar.iter().map(|p| p.id.clone()).collect() } else { d };
        self.main_mulai = Instant::now();
        let kini = d.iter().position(|i| i == self.cfg.s("/tampilan/aktif"));
        let i = match kini {
            _ if d.len() < 2 => 0,
            Some(k) if self.cfg.s("/playlist/urutan") == "acak" => (k + 1 + acak(d.len() - 1)) % d.len(),
            Some(k) => (k + 1) % d.len(),
            None => 0,
        };
        let id = d[i].clone();
        self.aktifkan(&id);
    }
    fn main_cek(&mut self) {
        if !self.cfg.b("/playlist/nyala") || (self.tingkat >= JEDA && !self.cfg.b("/playlist/saat_jeda")) || self.dilepas { return; }
        let d = self.main_daftar();
        if d.is_empty() { return; }
        let lama = self.cfg.s("/tampilan/aktif").to_string();
        let w = teks::sekarang();
        // Kelompok berganti (siang/malam, jam, hari): langsung pindah ke wallpaper kelompok itu.
        let kelompok = match self.cfg.s("/playlist/waktu") {
            "siangmalam" => Some((self.main_malam() as usize, 0)),
            "jam" => { let i = (w.wHour as usize * 60 + w.wMinute as usize) * d.len() / 1440; Some((i, i)) }
            "hari" => { let i = (w.wDayOfWeek as usize + 6) % 7; Some((i, i % d.len())) }
            _ => None,
        };
        if let Some((g, i)) = kelompok {
            if self.main_kelompok != Some(g) { self.main_kelompok = Some(g); self.main_mulai = Instant::now(); let id = d[i].clone(); self.aktifkan(&id); }
        } else { self.main_kelompok = None; }
        let berwaktu = matches!(self.cfg.s("/playlist/waktu"), "timer" | "siangmalam");
        if berwaktu && d.len() > 1 && self.main_mulai.elapsed().as_secs_f64() >= self.cfg.f("/playlist/menit").max(0.1) * 60. { self.main_maju(); }
        if self.cfg.s("/tampilan/aktif") != lama { self.terapkan(true); self.kirim_keadaan(); }
    }
    pub fn main_ulang_waktu(&mut self) { self.main_mulai = Instant::now(); self.main_kelompok = None; }

    // ---- Aksi ----
    pub fn buka_jendela(&mut self, id: String) {
        let r = RECT { left: 0, top: 0, right: 1280, bottom: 720 };
        let r = Rencana { kunci: "jendela".into(), penuh: r, kerja: r, bidang: Bidang { asal: [0.; 2], res: [1280., 720.] } };
        if let Some(l) = self.buat_layar(Tempat::Jendela, r, id) { self.layar.push(l); self.terapkan(false); }
    }
    pub fn tangkap(&mut self) -> Option<std::path::PathBuf> {
        let l = self.layar.iter().find(|l| l.tempat == Tempat::Desktop)?;
        let k = self.kertas.get(&l.id)?;
        if k.paket.web.is_some() { self.kabari("Wallpaper web belum bisa ditangkap."); return None; }
        let (w, h) = (l.r.penuh.right - l.r.penuh.left, l.r.penuh.bottom - l.r.penuh.top);
        let t = teks::sekarang();
        let f = sistem::folder_foto().join(format!("Wallpaper Studio {:04}-{:02}-{:02} {:02}{:02}{:02}.png", t.wYear, t.wMonth, t.wDay, t.wHour, t.wMinute, t.wSecond));
        self.gpu.foto(k, &self.isi_teks(k), w, h, &self.momen()).and_then(|d| crate::render::simpan_gambar(&f, &d, w, h)).ok()?;
        Some(f)
    }
    fn hotkey(&mut self, a: &str) {
        match a {
            "jeda" => self.jeda ^= true, "henti" => self.henti ^= true, "bisu" => self.bisu ^= true,
            "ikon" => { let v = !self.cfg.b("/ikon/sembunyi"); self.cfg.atur(&["ikon".into(), "sembunyi".into()], json!(v)); self.setelan_sistem(); }
            "foto" => { self.tangkap(); }
            "berikut" => { self.main_maju(); self.terapkan(true); }
            "galeri" => kirim(Aksi::Galeri),
            "saver" => { if let Ok(e) = std::env::current_exe() { let _ = std::process::Command::new(e).arg("/s").spawn(); } }
            _ => if let Some((j, n)) = a.split_once(':') { match j {
                "pakai" => { self.aktifkan(n); self.terapkan(true); }
                "playlist" => self.muat_playlist(n), "profil" => self.muat_profil(n), _ => {}
            } },
        }
        self.kirim_keadaan();
    }
    pub fn muat_playlist(&mut self, n: &str) {
        let Some(p) = self.cfg.v["playlist_simpan"].get(n).cloned() else { return };
        crate::cfg::gabung(&mut self.cfg.v["playlist"], p);
        self.cfg.atur(&["playlist".into(), "nyala".into()], json!(true));
        self.main_ulang_waktu();
        if let Some(id) = self.main_daftar().first().cloned() { self.aktifkan(&id); }
        self.terapkan(true);
    }
    pub fn muat_profil(&mut self, n: &str) {
        let Some(p) = self.cfg.v["profil"].get(n).cloned() else { return };
        self.cfg.atur(&["tampilan".into()], p);
        self.terapkan(true);
    }

    fn menu(&mut self) {
        unsafe {
            let Ok(m) = CreatePopupMenu() else { return };
            let centang = |b: bool| if b { MF_STRING | MF_CHECKED } else { MF_STRING };
            for (i, (s, f)) in [("Buka galeri", MF_STRING), ("", MF_SEPARATOR), ("Jeda", centang(self.jeda)), ("Henti (bebaskan memori)", centang(self.henti)), ("Bisukan", centang(self.bisu)),
                ("Wallpaper berikutnya", MF_STRING), ("Sembunyikan ikon desktop", centang(self.cfg.b("/ikon/sembunyi"))), ("", MF_SEPARATOR), ("Keluar", MF_STRING)].into_iter().enumerate() {
                let _ = AppendMenuW(m, f, i + 1, &HSTRING::from(s));
            }
            let mut p = POINT::default();
            let _ = GetCursorPos(&mut p);
            let _ = SetForegroundWindow(self.utama);
            let a = TrackPopupMenu(m, TPM_RETURNCMD | TPM_NONOTIFY, p.x, p.y, 0, self.utama, None).0;
            let _ = DestroyMenu(m);
            match a { 1 => kirim(Aksi::Galeri), 3 => self.hotkey("jeda"), 4 => self.hotkey("henti"), 5 => self.hotkey("bisu"), 6 => self.hotkey("berikut"), 7 => self.hotkey("ikon"), 9 => kirim(Aksi::Keluar), _ => {} }
        }
    }

    fn buka_galeri(&mut self) {
        unsafe {
            if let Some(g) = self.galeri { let _ = ShowWindow(g, if IsIconic(g).as_bool() { SW_RESTORE } else { SW_SHOW }); let _ = SetForegroundWindow(g); return; }
            let s = GetDpiForSystem() as i32;
            let Ok(h) = CreateWindowExW(WINDOW_EX_STYLE(0), KELAS_GALERI, w!("Wallpaper Studio"), WS_OVERLAPPEDWINDOW, CW_USEDEFAULT, CW_USEDEFAULT, 1180 * s / 96, 760 * s / 96, None, None, None, None) else { return };
            let gelap = (self.cfg.s("/umum/tema") != "terang") as u32;
            let _ = windows::Win32::Graphics::Dwm::DwmSetWindowAttribute(h, windows::Win32::Graphics::Dwm::DWMWA_USE_IMMERSIVE_DARK_MODE, (&gelap as *const u32).cast(), 4);
            SetClassLongPtrW(h, GCLP_HBRBACKGROUND, CreateSolidBrush(COLORREF(if gelap == 1 { 0x141414 } else { 0xf4f4f4 })).0 as isize);
            let _ = ShowWindow(h, SW_SHOW);
            let _ = SetForegroundWindow(h);
            self.galeri = Some(h);
        }
        self.daftar = paket::daftar();
        self.minta_web();
    }

    /// false = keluar
    pub fn jalankan(&mut self, a: Aksi) -> bool {
        match a {
            Aksi::Menu => self.menu(),
            Aksi::Galeri => self.buka_galeri(),
            Aksi::GaleriTutup => {
                if let Some(g) = self.galeri.take() { self.ditunda.retain(|h| *h != g); }
                if let Some(k) = self.galeri_web.take() { unsafe { let _ = k.Close(); } }
                self.ui_siap = false;
                self.buang_titipan();
                self.bingkai_video.take();
                // Tanpa pemakai, lepas WebView supaya prosesnya ikut mati.
                if !self.layar.iter().any(|l| l.web.is_some() || l.web_minta) { self.env = None; self.env_minta = false; }
            }
            Aksi::GaleriUkuran => if let (Some(k), Some(g)) = (&self.galeri_web, self.galeri) { web::pas(k, g); },
            Aksi::Ui(v) => self.ui(v),
            Aksi::Jatuh(f) => self.impor(f),
            Aksi::Hotkey(i) => if let Some(a) = self.hotkey.get(i.wrapping_sub(1)).cloned() { self.hotkey(&a); },
            Aksi::VideoSelesai => if self.video_berurutan() { self.main_maju(); self.terapkan(true); self.kirim_keadaan(); },
            Aksi::VideoGagal => self.kabari("Video tidak bisa diputar. Codec-nya mungkin belum ada di Windows; MP4 H.264 paling aman."),
            Aksi::EnvSiap(e) => { self.env = Some(e); self.minta_web(); }
            Aksi::EnvGagal(e) => { self.env_minta = false; pesan(self.galeri, &format!("WebView2 tidak bisa dibuka, jadi galeri dan wallpaper web tidak tersedia.\n\n{e}"), MB_ICONERROR); }
            Aksi::Kontrol(h, k) => {
                if self.galeri == Some(h) {
                    if web::galeri(&k, h).is_ok() { self.galeri_web = Some(k); }
                } else if let Some(i) = self.layar.iter().position(|l| l.hwnd == h && l.web_minta && l.web.is_none()) {
                    let id = self.layar[i].id.clone();
                    if let Some(p) = self.kertas.get(&id) {
                        let mut sifat = web::sifat(&p.paket);
                        if let (Some(o), Some(u)) = (sifat.as_object_mut(), self.cfg.v["prop"][&id]["web"].as_object()) { for (k, v) in u { if let Some(s) = o.get_mut(k) { s["value"] = v.clone(); } } }
                        if !sifat.is_object() { sifat = json!({}); }
                        if web::wallpaper(&k, h, &p.paket, &sifat).is_ok() { self.layar[i].web = Some(k); self.layar[i].web_tingkat = None; }
                    }
                } else { unsafe { let _ = k.Close(); } }
            }
            Aksi::WebSuara(h) => { if let Some(l) = self.layar.iter_mut().find(|l| l.hwnd == h) { l.suara = true; } self.setelan_sistem(); }
            Aksi::JendelaTutup(h) => { if let Some(i) = self.layar.iter().position(|l| l.hwnd == h) { let l = self.layar.remove(i); if let Some(w) = &l.web { unsafe { let _ = w.Close(); } } } self.muat_kertas(); }
            Aksi::Pasang => { self.buang_layar(|l| l.tempat == Tempat::Desktop); self.ikon_lama = (255, false); self.terapkan(false); self.kirim_keadaan(); }
            Aksi::Ikon => {
                self.tray_ada = false;
                if !self.bilah.explorer_baru() {
                    for k in ["bening", "sembunyi"] { self.cfg.atur(&["bilah".into(), k.into()], json!(false)); }
                    self.kabari("Pengaturan taskbar dimatikan karena Explorer berulang kali berhenti.");
                }
                self.setelan_sistem();
            }
            Aksi::Kunci(b) => self.kunci = b,
            Aksi::Layar(nyala) => self.mati = !nyala,
            Aksi::Keluar => return false,
        }
        true
    }

    pub fn tutup(&mut self) {
        self.cfg.simpan(true);
        self.buang_titipan();
        if self.tray_ada { self.tray(NIM_DELETE); }
        if self.ikon_lama != (255, false) { desktop::ikon(255, sistem::ikon_dimatikan()); }
        if let Some(k) = self.galeri_web.take() { unsafe { let _ = k.Close(); } }
        self.buang_layar(|_| true);
    }
}

/// PID proses-proses WebView milik kita.
fn web_pid(env: &web::Env) -> Vec<u32> {
    use webview2_com::Microsoft::Web::WebView2::Win32::*;
    let f = || -> Result<Vec<u32>> { unsafe {
        let d = env.cast::<ICoreWebView2Environment8>()?.GetProcessInfos()?;
        let mut n = 0;
        d.Count(&mut n)?;
        (0..n).map(|i| { let mut p = 0; d.GetValueAtIndex(i)?.ProcessId(&mut p)?; Ok(p as u32) }).collect()
    } };
    f().unwrap_or_default()
}
