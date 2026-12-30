//! Percakapan dengan galeri: mengirim keadaan dan menjalankan perintahnya.
use crate::{app::{pesan, App}, cfg, paket::{self, Paket}, render::{self, Momen}, sistem, teks, web};
use serde_json::{json, Value};
use std::{path::PathBuf, time::Instant};
use windows::{core::*, Win32::UI::{Controls::Dialogs::*, WindowsAndMessaging::*}};

const TW: i32 = 480;
const TH: i32 = 270;
/// Pratinjau di editor.
const EW: i32 = 960;
const EH: i32 = 540;
fn nama_thumb(id: &str) -> String {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    id.hash(&mut h);
    format!("{:016x}.jpg", h.finish())
}

impl App {
    pub fn kabari(&self, s: &str) {
        match &self.galeri_web { Some(k) if self.ui_siap => web::kirim_ui(k, &json!({"op": "kabar", "teks": s})), _ if self.saver => {}, _ => { pesan(self.galeri, s, MB_ICONWARNING); } }
    }

    /// Buat ulang gambar kecil untuk galeri kalau belum ada atau dipaksa.
    pub fn thumb(&mut self, id: &str, paksa: bool) {
        let f = web::folder_thumb().join(nama_thumb(id));
        let Some(p) = self.daftar.iter().find(|p| p.id == id).cloned() else { return };
        let dir = paket::folder_wallpaper();
        if f.exists() && !(paksa || matches!(p.jenis(), "gelombang" | "polos")) { return; }
        let _ = std::fs::create_dir_all(web::folder_thumb());
        let _ = match p.jenis() {
            // Kalau sedang diputar, ambil langsung dari frame-nya; selain itu minta Explorer.
            "video" if self.kertas.get(id).is_some_and(|k| k.video.as_ref().is_some_and(|v| v.srv.is_some())) => {
                let k = &self.kertas[id];
                self.gpu.foto(k, &self.isi_teks(k), TW, TH, &Momen::default()).and_then(|d| render::simpan_gambar(&f, &d, TW, TH))
            }
            "web" => match p.pratinjau.as_ref().filter(|g| !g.starts_with("http")) { Some(g) => render::kecilkan(&dir.join(g), &f, TW, TH), None => Ok(()) },
            _ => match self.foto(&p, &dir, TW, TH) { Ok((d, _)) => render::simpan_gambar(&f, &d, TW, TH), Err(_) => Ok(()) },
        };
    }
    fn foto(&self, p: &Paket, dir: &std::path::Path, w: i32, h: i32) -> std::result::Result<(Vec<u8>, Vec<f32>), String> {
        let info = teks::Info { jam24: self.cfg.b("/umum/jam24"), indonesia: self.cfg.s("/umum/bahasa") == "id", lagu: "Judul Lagu".into(), artis: "Artis".into(), cpu: 12, ram: 48, baterai: 90 };
        let kini = teks::sekarang();
        let isi: Vec<_> = p.teks().map(|t| teks::isi(&t.isi, &kini, &info)).collect();
        // Dirender dua kali lebih besar supaya tepinya halus setelah dikecilkan browser.
        let mut k = self.gpu.siapkan(p, dir, self.cfg.prop(&p.id), w, h)?;
        // Video yang belum punya gambar kecil di Windows tetap bisa diedit, latarnya hitam.
        if let Some(v) = &p.video {
            // Diingat, supaya menggeser lapisan di editor tidak membuka videonya berulang kali.
            let mut ingat = self.bingkai_video.borrow_mut();
            if ingat.as_ref().is_none_or(|i| i.0 != *v) {
                let f = dir.join(v);
                let (d, w, h) = sistem::thumbnail(&f, w, h).or_else(|_| crate::video::satu_frame(&f)).unwrap_or((vec![0; 4], 1, 1));
                *ingat = Some((v.clone(), d, w, h));
            }
            if let Some((_, d, w, h)) = ingat.as_ref() { let _ = self.gpu.pasang_latar(&mut k, d, *w, *h); }
        }
        self.gpu.foto(&k, &isi, w, h, &Momen { detik: 40., spektrum: std::array::from_fn(|i| 0.5 + 0.4 * (i as f32 * 0.5).sin()), ..Default::default() }).map(|d| (d, k.rasio_foto())).map_err(|e| e.message())
    }

    pub fn kirim_keadaan(&mut self) {
        if !self.ui_siap { return; }
        let dir = paket::folder_wallpaper();
        let daftar: Vec<Value> = self.daftar.iter().map(|p| {
            let t = web::folder_thumb().join(nama_thumb(&p.id));
            let waktu = |f: PathBuf| std::fs::metadata(f).and_then(|m| m.modified()).ok().and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map_or(0, |d| d.as_millis() as u64);
            let ukuran: u64 = if p.id.is_empty() { 0 } else { p.berkas().iter().filter_map(|f| std::fs::metadata(dir.join(f)).ok()).map(|m| m.len()).sum() };
            json!({ "id": p.id, "nama": p.nama, "jenis": p.jenis(), "ukuran": ukuran, "tanggal": if p.id.is_empty() { 0 } else { waktu(dir.join(&p.id)) },
                "thumb": t.exists().then(|| format!("https://thumb.example/{}?{}", nama_thumb(&p.id), waktu(t))), "sifat": web::sifat(p),
                "url": p.web.as_ref().filter(|w| w.starts_with("http")) })
        }).collect();
        let monitor: Vec<Value> = crate::desktop::monitor().iter().map(|m| json!({ "nama": m.nama, "x": m.penuh.left, "y": m.penuh.top, "w": m.penuh.right - m.penuh.left, "h": m.penuh.bottom - m.penuh.top, "utama": m.utama })).collect();
        let font: Vec<String> = std::fs::read_dir(paket::akar().join("fonts")).into_iter().flatten().flatten().map(|e| e.file_name().to_string_lossy().into_owned()).collect();
        // Font Windows yang enak dilihat ikut ditawarkan, tanpa disalin.
        let font: Vec<String> = font.into_iter().chain(["segoeui.ttf", "segoeuil.ttf", "seguisb.ttf", "segoeuib.ttf", "bahnschrift.ttf", "arial.ttf", "arialbd.ttf", "impact.ttf", "georgia.ttf", "times.ttf", "consola.ttf", "comic.ttf"]
            .into_iter().filter(|f| std::path::Path::new(r"C:\Windows\Fonts").join(f).exists()).map(String::from)).collect();
        let v = json!({ "op": "keadaan", "cfg": self.cfg.v, "prop": cfg::prop_bawaan(), "daftar": daftar, "monitor": monitor, "font": font, "jeda": self.jeda, "henti": self.henti, "bisu": self.bisu,
            "autostart": sistem::autostart(), "versi": env!("CARGO_PKG_VERSION") });
        if let Some(k) = &self.galeri_web { web::kirim_ui(k, &v); }
    }

    pub fn impor(&mut self, berkas: Vec<PathBuf>) {
        let mut salah = vec![];
        let mut baru = None;
        for f in berkas {
            // project.json lebih lengkap daripada file yang kebetulan diseret dari folder yang sama.
            let gpu = &self.gpu;
            match paket::impor(&f, |p, dir| gpu.siapkan(p, dir, cfg::Prop::dari(&cfg::prop_bawaan(), true), TW, TH).map(|_| ())) {
                Ok(Some(id)) => baru = Some(id),
                Ok(None) => {}
                Err(e) => salah.push(format!("{}: {e}", f.file_name().unwrap_or_default().to_string_lossy())),
            }
        }
        self.daftar = paket::daftar();
        if let Some(id) = baru { self.pakai_baru(&id); } else { self.kirim_keadaan(); }
        if !salah.is_empty() { self.kabari(&salah.join("\n")); }
    }
    fn pakai_baru(&mut self, id: &str) {
        self.daftar = paket::daftar();
        let semua: Vec<String> = self.daftar.iter().map(|p| p.id.clone()).collect();
        for i in semua { self.thumb(&i, i == id); }
        self.aktifkan(id);
        self.terapkan(true);
        if self.daftar.iter().any(|p| p.id == id && p.video.is_some()) { self.thumb_kotor = Some((id.into(), Instant::now())); }
        self.kirim_keadaan();
    }

    fn pilih_berkas(&self, saring: PCWSTR, judul: PCWSTR, banyak: bool) -> Vec<PathBuf> {
        let mut b = vec![0u16; 32768];
        let mut o = OPENFILENAMEW { lStructSize: size_of::<OPENFILENAMEW>() as u32, hwndOwner: self.galeri.unwrap_or_default(),
            lpstrFilter: saring,
            lpstrFile: PWSTR(b.as_mut_ptr()), nMaxFile: b.len() as u32, lpstrTitle: judul, Flags: OFN_FILEMUSTEXIST | OFN_NOCHANGEDIR | OFN_EXPLORER | if banyak { OFN_ALLOWMULTISELECT } else { Default::default() }, ..Default::default() };
        if !unsafe { GetOpenFileNameW(&mut o) }.as_bool() { return vec![]; }
        // Satu file: jalur penuh. Banyak file: folder, lalu nama-namanya.
        let v: Vec<String> = b.split(|c| *c == 0).take_while(|s| !s.is_empty()).map(String::from_utf16_lossy).collect();
        if v.len() == 1 { vec![v[0].clone().into()] } else { v[1..].iter().map(|n| PathBuf::from(&v[0]).join(n)).collect() }
    }

    /// Buang salinan gambar yang dipilih di editor tapi wallpapernya tidak jadi disimpan.
    pub fn buang_titipan(&mut self) {
        let pakai: Vec<String> = paket::daftar().iter().flat_map(|p| p.berkas()).collect();
        for f in self.titipan.drain(..).filter(|f| !pakai.contains(f)) { let _ = std::fs::remove_file(paket::folder_wallpaper().join(f)); }
    }

    fn hapus(&mut self, id: &str) {
        let Some(p) = self.daftar.iter().find(|p| p.id == id && !id.is_empty()).cloned() else { return };
        let dir = paket::folder_wallpaper();
        // Berkas yang masih dipakai wallpaper lain jangan ikut dihapus.
        let berkas: Vec<PathBuf> = p.berkas().into_iter().filter(|f| self.daftar.iter().filter(|q| q.berkas().contains(f)).count() == 1).map(|f| dir.join(f)).collect();
        self.daftar.retain(|q| q.id != id);
        // Lepas dulu dari layar, supaya video yang sedang diputar tidak mengunci filenya.
        self.terapkan(false);
        if !sistem::buang(&berkas) { self.kabari("Sebagian file gagal dihapus, mungkin masih dipakai aplikasi lain."); }
        let _ = std::fs::remove_file(web::folder_thumb().join(nama_thumb(id)));
        self.daftar = paket::daftar();
        if !self.daftar.iter().any(|q| q.id == id) {
            for k in ["prop", "preset", "folder"] { self.cfg.atur(&[k.into(), id.into()], Value::Null); }
            self.cfg.atur(&["hotkey".into(), format!("pakai:{id}")], Value::Null);
            for l in ["/favorit", "/playlist/item", "/playlist/malam"] { if let Some(a) = self.cfg.v.pointer_mut(l).and_then(Value::as_array_mut) { a.retain(|v| v != id); } }
            if self.cfg.s("/tampilan/aktif") == id { self.aktifkan(""); }
        }
        self.terapkan(false);
        self.kirim_keadaan();
    }

    fn isi_paket(&self, id: &str) -> String {
        if id.is_empty() { paket::bawaan().into() } else { std::fs::read_to_string(paket::folder_wallpaper().join(id)).unwrap_or_default() }
    }

    pub fn ui(&mut self, v: Value) {
        let s = |k: &str| v[k].as_str().unwrap_or("").to_string();
        match v["op"].as_str().unwrap_or("") {
            "siap" => {
                self.ui_siap = true;
                for id in self.daftar.iter().map(|p| p.id.clone()).collect::<Vec<_>>() { self.thumb(&id, false); }
                self.kirim_keadaan();
            }
            "atur" => {
                let jalur: Vec<String> = v["jalur"].as_array().into_iter().flatten().filter_map(|j| j.as_str().map(String::from)).collect();
                if !self.cfg.v.get(jalur.first().map_or("", |s| s)).is_some_and(|_| true) { return; }
                self.cfg.atur(&jalur, v["nilai"].clone());
                match jalur[0].as_str() {
                    "prop" => if let Some(id) = jalur.get(1) {
                        self.thumb_kotor = Some((id.clone(), Instant::now()));
                        if jalur.get(2).is_some_and(|k| k == "web") {
                            let mut o = json!({}); o[jalur.get(3).map_or("", |s| s)] = json!({ "value": v["nilai"] });
                            for l in self.layar.iter().filter(|l| l.id == *id) { if let Some(k) = &l.web { web::js(k, &format!("window.__studio&&__studio.p({o})")); } }
                        }
                    },
                    "playlist" => self.main_ulang_waktu(),
                    "saver" => { let (n, m) = (self.cfg.b("/saver/nyala"), self.cfg.f("/saver/menit") as u32); if let Err(e) = sistem::atur_saver(n, m) { self.kabari(&e); } }
                    _ => {}
                }
                self.terapkan(true);
                if v["balas"] == true { self.kirim_keadaan(); }
            }
            "pakai" => {
                let (id, m) = (s("id"), s("monitor"));
                if m.is_empty() { self.cfg.atur(&["tampilan".into(), "monitor".into()], json!({})); self.aktifkan(&id); } else { self.cfg.atur(&["tampilan".into(), "monitor".into(), m], json!(id)); }
                self.main_ulang_waktu();
                self.terapkan(true);
                // Thumbnail video yang belum ada diambil begitu frame pertamanya tampil.
                let id = s("id");
                if !web::folder_thumb().join(nama_thumb(&id)).exists() { self.thumb_kotor = Some((id, Instant::now())); }
                self.kirim_keadaan();
            }
            "tambah" => { let f = self.pilih_berkas(w!("Semua yang didukung\0*.wallpaper;*.png;*.jpg;*.jpeg;*.bmp;*.webp;*.gif;*.mp4;*.webm;*.mkv;*.wmv;*.avi;*.mov;*.m4v;*.html;*.htm;project.json;*.ttf;*.otf\0"), w!("Tambah wallpaper"), true); if !f.is_empty() { self.impor(f); } }
            "url" => {
                let u = s("url").trim().to_string();
                if !u.starts_with("https://") && !u.starts_with("http://") { self.kabari("Alamatnya harus diawali https://"); return; }
                let nama = s("nama").replace(['\n', '\r'], " ");
                let nama = if nama.trim().is_empty() { u.split('/').nth(2).unwrap_or("web").to_string() } else { nama };
                match paket::tulis_baru(&nama, &format!("nama = {nama}\nweb = {u}\n")) { Ok(id) => self.pakai_baru(&id), Err(e) => self.kabari(&e) }
            }
            "hapus" => self.hapus(&s("id")),
            "jeda" => { self.jeda ^= true; self.kirim_keadaan(); }
            "henti" => { self.henti ^= true; self.kirim_keadaan(); }
            "bisu" => { self.bisu ^= true; self.kirim_keadaan(); }
            "berikut" => { self.main_maju(); self.terapkan(true); self.kirim_keadaan(); }
            "autostart" => { sistem::atur_autostart(v["nilai"] == true); self.kirim_keadaan(); }
            "jendela" => self.buka_jendela(s("id")),
            "saver_coba" => { if let Ok(e) = std::env::current_exe() { let _ = std::process::Command::new(e).arg("/s").spawn(); } }
            "foto" => if let Some(f) = self.tangkap() { self.kabari(&format!("Tersimpan di {}", f.display())); },
            "wallpaper_windows" => match self.tangkap() { Some(f) if sistem::jadikan_wallpaper(&f) => self.kabari("Gambar ini sekarang jadi wallpaper Windows biasa."), _ => self.kabari("Gagal mengganti wallpaper Windows.") },
            "folder" => { let _ = std::fs::create_dir_all(paket::folder_wallpaper()); sistem::buka(&paket::folder_wallpaper().to_string_lossy()); }
            "muat_playlist" => { self.muat_playlist(&s("nama")); self.kirim_keadaan(); }
            "muat_profil" => { self.muat_profil(&s("nama")); self.kirim_keadaan(); }
            "setelan_ulang" => { self.cfg.v = cfg::bawaan(); self.cfg.tandai(); self.terapkan(false); self.kirim_keadaan(); }
            "editor_buka" => { let o = json!({ "op": "editor", "id": s("id"), "teks": Paket::lengkap(v["teks"].as_str().unwrap_or(&self.isi_paket(&s("id")))), "bawaan": paket::bawaan() }); self.balas(&o); }
            // Gambar atau video untuk wallpaper yang sedang disusun di editor.
            "editor_berkas" => {
                let video = s("jenis") == "video";
                let saring = if video { w!("Video\0*.mp4;*.webm;*.mkv;*.wmv;*.avi;*.mov;*.m4v\0") } else { w!("Gambar\0*.png;*.webp;*.jpg;*.jpeg;*.bmp;*.gif\0") };
                let Some(f) = self.pilih_berkas(saring, if video { w!("Pilih video") } else { w!("Pilih gambar") }, false).pop() else { return };
                match paket::simpan_berkas(&f) {
                    Ok(n) => { self.titipan.push(n.clone()); self.balas(&json!({ "op": "editor_berkas", "untuk": v["untuk"], "nama": n })); }
                    Err(e) => self.kabari(&e),
                }
            }
            "editor_lihat" => {
                let hasil = Paket::baca("pratinjau.wallpaper", &s("teks")).and_then(|p| match p.jenis() { "web" => Err("wallpaper web tidak bisa diedit di sini".into()), _ => self.foto(&p, &paket::folder_wallpaper(), EW, EH) });
                let f = web::folder_thumb().join("editor.jpg");
                let o = match hasil.and_then(|(d, r)| render::simpan_gambar(&f, &d, EW, EH).map(|_| r).map_err(|e| e.message())) {
                    Ok(r) => json!({ "op": "editor_foto", "rasio": r, "url": format!("https://thumb.example/editor.jpg?{}", self.umur_ms()) }),
                    Err(e) => json!({ "op": "editor_foto", "salah": e }),
                };
                self.balas(&o);
            }
            "editor_simpan" => {
                let (isi, id) = (s("teks"), s("id"));
                let p = match Paket::baca("x.wallpaper", &isi) { Ok(p) => p, Err(e) => return self.kabari(&e) };
                if p.jenis() != "web" { if let Err(e) = self.gpu.siapkan(&p, &paket::folder_wallpaper(), self.cfg.prop(&id), TW, TH) { return self.kabari(&e); } }
                // Bawaan tidak pernah ditimpa; hasilnya selalu jadi wallpaper baru.
                let hasil = if v["timpa"] == true && self.daftar.iter().any(|p| p.id == id && !id.is_empty()) {
                    std::fs::write(paket::folder_wallpaper().join(&id), &isi).map(|_| id.clone()).map_err(|e| e.to_string())
                } else { paket::tulis_baru(&p.nama, &isi) };
                match hasil {
                    Ok(id) => { self.kertas.remove(&id); self.pakai_baru(&id); self.balas(&json!({ "op": "editor_selesai", "id": id })); }
                    Err(e) => self.kabari(&e),
                }
            }
            _ => {}
        }
    }
    fn balas(&self, v: &Value) { if let Some(k) = &self.galeri_web { web::kirim_ui(k, v); } }
    fn umur_ms(&self) -> u128 { std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis()) }
}
