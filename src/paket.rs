//! File wallpaper (.wallpaper), pengaturan, dan import.
use std::{fs, path::{Path, PathBuf}};

/// Isi wallpaper bawaan. File `bawaan.wallpaper` di samping exe menggantikannya, kalau ada dan valid.
pub fn bawaan() -> &'static str {
    static ISI: std::sync::OnceLock<String> = std::sync::OnceLock::new();
    ISI.get_or_init(|| fs::read_to_string(akar().join("bawaan.wallpaper")).ok()
        .filter(|s| Paket::baca("", s).is_ok()).unwrap_or_else(|| include_str!("waves.wallpaper").into()))
}
/// Nilai awal kalau hanya salah satu lengkungan yang ditulis.
const LENGKUNG: [[f32; 4]; 2] = [[0.4, -0.17, 1.5, -0.35], [0.74, 0.13, 1.9, 0.25]];
const PEMISAH_SHADER: &str = "[shader]";

#[derive(Clone, Debug, PartialEq)]
pub struct Teks { pub kunci: String, pub x: f32, pub y: f32, pub tinggi: f32, pub font: String, pub isi: String }

#[derive(Clone, Debug)]
pub struct Paket {
    /// Nama file di folder wallpapers; kosong untuk bawaan.
    pub id: String,
    pub nama: String,
    pub warna: [[f32; 4]; 6],
    pub lengkung: [[f32; 4]; 2],
    /// Gambar bentuk lapisan (lihat bentuk.hlsl), pengganti rumus `lengkung`.
    pub bentuk: Option<String>,
    pub gelombang: [f32; 4],
    pub warna_teks: [f32; 4],
    pub teks: Vec<Teks>,
    pub gambar: Option<String>,
    pub video: Option<String>,
    /// Alamat https:// atau jalur di dalam folder wallpapers.
    pub web: Option<String>,
    pub pratinjau: Option<String>,
    pub shader: Option<String>,
}

pub fn warna(s: &str) -> Result<[f32; 4], String> {
    let h = s.trim().trim_start_matches('#');
    let v = u32::from_str_radix(h, 16).ok().filter(|_| h.len() == 6).ok_or(format!("warna tidak valid: {s}"))?;
    Ok([(v >> 16 & 255) as f32 / 255., (v >> 8 & 255) as f32 / 255., (v & 255) as f32 / 255., 1.])
}
fn angka(s: &str) -> Result<f32, String> {
    s.trim().parse::<f32>().ok().filter(|v| v.is_finite()).ok_or(format!("angka tidak valid: {s}"))
}
fn empat(s: &str) -> Result<[f32; 4], String> {
    let v = s.split(',').map(angka).collect::<Result<Vec<_>, _>>()?;
    v.try_into().map_err(|_| format!("butuh 4 angka: {s}"))
}
/// Hanya nama file, supaya paket tidak bisa menunjuk ke luar foldernya.
fn nama_file(s: &str) -> Result<String, String> {
    let s = s.trim();
    if s.is_empty() || s.contains(['/', '\\', ':']) || s == ".." { return Err(format!("nama file tidak valid: {s}")); }
    Ok(s.into())
}

/// https:// atau jalur relatif yang tidak keluar dari folder wallpapers.
fn alamat(s: &str) -> Result<String, String> {
    let s = s.trim();
    let aman = !s.contains(['\\', ':']) && !s.starts_with('/') && s.split('/').all(|b| !b.is_empty() && b != ".." && b != ".");
    if s.starts_with("https://") || s.starts_with("http://") || aman { Ok(s.into()) } else { Err(format!("alamat tidak valid: {s}")) }
}

impl Paket {
    pub fn jenis(&self) -> &'static str {
        if self.web.is_some() { "web" } else if self.video.is_some() { "video" } else if self.gambar.is_some() { "gambar" } else { "gelombang" }
    }
    /// Semua file dan folder milik paket ini di folder wallpapers.
    pub fn berkas(&self) -> Vec<String> {
        let web = self.web.as_ref().filter(|w| !w.starts_with("http")).and_then(|w| w.split('/').next()).map(String::from);
        [Some(self.id.clone()), self.gambar.clone(), self.video.clone(), web].into_iter().flatten().collect()
    }
    /// Kunci yang tidak ditulis memakai nilai bawaan.
    pub fn baca(id: &str, isi: &str) -> Result<Paket, String> {
        let isi = isi.trim_start_matches('\u{feff}');
        let (atas, shader) = match isi.split_once(PEMISAH_SHADER) {
            Some((a, s)) => (a, Some(s.to_string())),
            None => (isi, None),
        };
        let mut p = if id.is_empty() {
            Paket { id: String::new(), nama: String::new(), warna: [[0.; 4]; 6], lengkung: LENGKUNG, bentuk: None, gelombang: [0.; 4],
                warna_teks: [1.; 4], teks: vec![], gambar: None, video: None, web: None, pratinjau: None, shader: None }
        } else {
            let mut p = Paket::baca("", bawaan())?;
            p.id = id.into();
            p.nama = Path::new(id).file_stem().unwrap_or_default().to_string_lossy().into();
            p
        };
        p.shader = shader;
        for baris in atas.lines().map(str::trim).filter(|b| !b.is_empty() && !b.starts_with(['#', ';'])) {
            let (k, v) = baris.split_once('=').ok_or(format!("baris tidak dikenali: {baris}"))?;
            let (k, v) = (k.trim(), v.trim());
            match k {
                "nama" => p.nama = v.into(),
                "lapisan1" | "lapisan2" | "lapisan3" => {
                    let i = (k.as_bytes()[7] - b'1') as usize * 2;
                    let (a, b) = v.split_once(',').unwrap_or((v, v));
                    p.warna[i] = warna(a)?;
                    p.warna[i + 1] = warna(b)?;
                }
                "lengkung1" => { p.lengkung[0] = empat(v)?; p.bentuk = None; }
                "lengkung2" => { p.lengkung[1] = empat(v)?; p.bentuk = None; }
                "bentuk" => p.bentuk = Some(nama_file(v)?),
                "gelombang" => p.gelombang = empat(v)?,
                "warna_teks" => p.warna_teks = warna(v)?,
                "gambar" => p.gambar = Some(nama_file(v)?),
                "video" => { p.video = Some(nama_file(v)?); p.gelombang[0] = 0.; p.teks.clear(); }
                "web" => { p.web = Some(alamat(v)?); p.teks.clear(); }
                "pratinjau" => p.pratinjau = Some(alamat(v)?),
                "hari" | "tanggal" | "jam" | "teks" => {
                    let lama = p.teks.iter().position(|t| t.kunci == k && k != "teks");
                    if v == "tidak" { if let Some(i) = lama { p.teks.remove(i); } continue; }
                    let b: Vec<_> = v.splitn(5, ',').collect();
                    if b.len() < 4 || (k == "teks" && b.len() < 5) { return Err(format!("{k}: butuh x, y, tinggi, font{}", if k == "teks" { ", isi" } else { "" })); }
                    let tinggi = angka(b[2])?;
                    if !(0.001..=0.5).contains(&tinggi) { return Err(format!("{k}: tinggi huruf harus 0.001 sampai 0.5")); }
                    let isi = b.get(4).map(|s| s.trim()).unwrap_or(match k { "hari" => "{hari_lebar}", "tanggal" => "{tgl} {bulan} {tahun}", _ => "-{jam}:{menit}-" });
                    let t = Teks { kunci: k.into(), x: angka(b[0])?, y: angka(b[1])?, tinggi, font: nama_file(b[3])?, isi: isi.into() };
                    match lama { Some(i) => p.teks[i] = t, None => p.teks.push(t) }
                }
                _ => return Err(format!("pengaturan tidak dikenal: {k}")),
            }
        }
        Ok(p)
    }
}

pub fn akar() -> PathBuf {
    std::env::current_exe().ok().and_then(|p| p.parent().map(Into::into)).unwrap_or_default()
}
pub fn folder_wallpaper() -> PathBuf { akar().join("wallpapers") }

/// Bawaan dulu, lalu milik user urut nama. File rusak dilewati.
pub fn daftar() -> Vec<Paket> {
    let mut v: Vec<Paket> = fs::read_dir(folder_wallpaper()).into_iter().flatten().flatten()
        .filter(|e| ekstensi(&e.path()) == "wallpaper")
        .filter_map(|e| Paket::baca(&e.file_name().to_string_lossy(), &fs::read_to_string(e.path()).ok()?).ok())
        .collect();
    v.sort_by_key(|p| p.nama.to_lowercase());
    v.insert(0, Paket::baca("", bawaan()).expect("paket bawaan valid"));
    v
}
pub fn ekstensi(p: &Path) -> String { p.extension().unwrap_or_default().to_string_lossy().to_lowercase() }

fn nama_bebas(dir: &Path, asal: &Path, ext: &str) -> PathBuf {
    let dasar = asal.file_stem().unwrap_or_default().to_string_lossy().into_owned();
    (1..).map(|i| dir.join(if i == 1 { format!("{dasar}.{ext}") } else { format!("{dasar}-{i}.{ext}") }))
        .find(|p| !p.exists() && !p.with_extension("wallpaper").exists()).unwrap()
}

const BATAS_FOLDER: u64 = 500 << 20;
fn ukuran_folder(d: &Path, sisa: &mut u64) -> bool {
    fs::read_dir(d).into_iter().flatten().flatten().all(|e| match e.metadata() {
        Ok(m) if m.is_dir() => ukuran_folder(&e.path(), sisa),
        Ok(m) => { let cukup = *sisa >= m.len(); *sisa = sisa.saturating_sub(m.len()); cukup }
        Err(_) => true,
    })
}
fn salin_folder(dari: &Path, ke: &Path) -> std::io::Result<()> {
    fs::create_dir_all(ke)?;
    for e in fs::read_dir(dari)?.flatten() {
        let t = ke.join(e.file_name());
        if e.file_type()?.is_dir() { salin_folder(&e.path(), &t)? } else { fs::copy(e.path(), t)?; }
    }
    Ok(())
}
fn nama(p: &Path) -> String { p.file_name().unwrap_or_default().to_string_lossy().into_owned() }
fn salah(e: std::io::Error) -> String { format!("gagal menyalin: {e}") }

/// Tulis paket baru dengan nama file yang belum dipakai.
pub fn tulis_baru(judul: &str, isi: &str) -> Result<String, String> {
    fs::create_dir_all(folder_wallpaper()).map_err(salah)?;
    let bersih: String = judul.chars().map(|c| if c.is_alphanumeric() || " -_()".contains(c) { c } else { '-' }).take(60).collect();
    let bersih = if bersih.trim().is_empty() { "wallpaper".into() } else { bersih.trim().to_string() };
    let t = nama_bebas(&folder_wallpaper(), Path::new(&format!("{bersih}.x")), "wallpaper");
    fs::write(&t, isi).map_err(salah)?;
    Ok(nama(&t))
}

fn impor_web(html: &Path, judul: &str, pratinjau: Option<&str>) -> Result<Option<String>, String> {
    let asal = html.parent().ok_or("folder tidak ditemukan")?;
    if !ukuran_folder(asal, &mut BATAS_FOLDER.clone()) { return Err("folder web lebih dari 500 MB. Taruh file web-nya di folder tersendiri dulu.".into()); }
    let bersih: String = judul.chars().filter(|c| c.is_alphanumeric() || "-_ ".contains(*c)).take(60).collect();
    let tujuan = nama_bebas(&folder_wallpaper(), Path::new(&format!("{}.x", if bersih.trim().is_empty() { "web" } else { bersih.trim() })), "web");
    salin_folder(asal, &tujuan).map_err(salah)?;
    let f = nama(&tujuan);
    let mut isi = format!("nama = {judul}\nweb = {f}/{}\n", nama(html));
    if let Some(g) = pratinjau { isi += &format!("pratinjau = {f}/{g}\n"); }
    tulis_baru(judul, &isi).map(Some)
}

/// Salin wallpaper ke perpustakaan. `cek` memastikan paket bisa dirender sebelum disimpan.
/// Mengembalikan id baru, atau None kalau yang ditambah hanya font.
pub fn impor(asal: &Path, cek: impl Fn(&Paket, &Path) -> Result<(), String>) -> Result<Option<String>, String> {
    let dir = folder_wallpaper();
    fs::create_dir_all(&dir).map_err(salah)?;
    let ext = ekstensi(asal);
    let folder_asal = asal.parent().unwrap_or(Path::new("."));
    let judul = asal.file_stem().unwrap_or_default().to_string_lossy().into_owned();
    match ext.as_str() {
        "ttf" | "otf" => {
            fs::create_dir_all(akar().join("fonts")).map_err(salah)?;
            fs::copy(asal, akar().join("fonts").join(nama(asal))).map_err(salah)?;
            Ok(None)
        }
        "wallpaper" => {
            let mut isi = fs::read_to_string(asal).map_err(|e| format!("gagal membaca: {e}"))?;
            let p = Paket::baca(&nama(asal), &isi)?;
            if p.web.as_ref().is_some_and(|w| !w.starts_with("http")) { return Err("untuk wallpaper web, tambahkan file .html-nya langsung".into()); }
            cek(&p, folder_asal)?;
            for (kunci, f) in [("gambar", &p.gambar), ("video", &p.video)] {
                let Some(f) = f else { continue };
                let sumber = folder_asal.join(f);
                let salinan = nama_bebas(&dir, &sumber, &ekstensi(&sumber));
                fs::copy(&sumber, &salinan).map_err(salah)?;
                // Nama file bisa berubah karena bentrok, jadi tulis ulang barisnya.
                isi = isi.lines().map(|b| match b.split_once('=') {
                    Some((k, _)) if k.trim() == kunci => format!("{kunci} = {}", nama(&salinan)),
                    _ => b.to_string(),
                }).collect::<Vec<_>>().join("\n");
            }
            tulis_baru(&judul, &isi).map(Some)
        }
        "png" | "jpg" | "jpeg" | "bmp" | "webp" | "gif" | "mp4" | "webm" | "mkv" | "wmv" | "avi" | "mov" | "m4v" => {
            let kunci = if ["png", "jpg", "jpeg", "bmp", "webp", "gif"].contains(&ext.as_str()) { "gambar" } else { "video" };
            cek(&Paket::baca(&nama(asal), &format!("{kunci} = {}", nama(asal)))?, folder_asal)?;
            let salinan = nama_bebas(&dir, asal, &ext);
            fs::copy(asal, &salinan).map_err(salah)?;
            tulis_baru(&judul, &format!("nama = {judul}\n{kunci} = {}\n", nama(&salinan))).map(Some)
        }
        "html" | "htm" => impor_web(asal, &judul, None),
        // Proyek Wallpaper Engine tipe video dan web.
        "json" => {
            let j: serde_json::Value = serde_json::from_str(fs::read_to_string(asal).map_err(|e| e.to_string())?.trim_start_matches('\u{feff}'))
                .map_err(|_| "bukan project.json yang valid")?;
            let s = |k: &str| j[k].as_str().unwrap_or_default().to_string();
            let (judul, file) = (s("title").replace(['\n', '\r'], " "), nama_file(&s("file"))?);
            match s("type").to_lowercase().as_str() {
                "web" => impor_web(&folder_asal.join(file), &judul, j["preview"].as_str()),
                "video" => {
                    let sumber = folder_asal.join(&file);
                    let salinan = nama_bebas(&dir, &sumber, &ekstensi(&sumber));
                    fs::copy(&sumber, &salinan).map_err(salah)?;
                    tulis_baru(&judul, &format!("nama = {judul}\nvideo = {}\n", nama(&salinan))).map(Some)
                }
                t => Err(format!("wallpaper Wallpaper Engine tipe \"{t}\" belum bisa dibuka, baru video dan web")),
            }
        }
        _ => Err("format belum didukung. Pakai .wallpaper, gambar, video, .html, project.json, atau font".into()),
    }
}

#[cfg(test)]
mod tes {
    use super::*;
    #[test]
    fn bawaan_dan_variasi() {
        let a = Paket::baca("", bawaan()).unwrap();
        assert_eq!(a.nama, "Waves");
        let b = Paket::baca("biru.wallpaper", "lapisan1=#0000ff\njam=tidak\n[shader]\nfloat3 x;").unwrap();
        assert_eq!((b.nama.as_str(), b.warna[0][2], b.warna[2]), ("biru", 1.0, a.warna[2]));
        let g = Paket::baca("g.wallpaper", "bentuk = a.png").unwrap();
        assert!(a.bentuk.is_none() && g.bentuk.as_deref() == Some("a.png") && Paket::baca("l.wallpaper", "bentuk = a.png\nlengkung1 = 0.3, 0.2, 3, 0").unwrap().bentuk.is_none());
        assert!(b.teks.len() == 2 && b.teks[0] == a.teks[0] && b.shader.is_some());
        let c = Paket::baca("c.wallpaper", "teks = 0.5, 0.7, 0.02, a.ttf, Halo, {lagu}\njam = 0.1, 0.1, 0.05, b.ttf").unwrap();
        assert_eq!((c.teks.len(), c.teks[3].isi.as_str(), c.teks[2].x, c.teks[2].isi.as_str()), (4, "Halo, {lagu}", 0.1, "-{jam}:{menit}-"));
        let v = Paket::baca("v.wallpaper", "video = a.mp4").unwrap();
        assert!(v.teks.is_empty() && v.jenis() == "video" && v.berkas() == ["v.wallpaper", "a.mp4"]);
    }
    #[test]
    fn tolak_yang_salah() {
        for s in ["gambar=../x.png", "gambar=C:x.png", "lapisan1=merah", "gelombang=1,2", "ngawur=1", "jam=0,0,9,a.ttf", "teks=0,0,0.1,a.ttf", "web=../a.html", "web=file:///c:/a", "web=a//b"] {
            assert!(Paket::baca("x.wallpaper", s).is_err(), "{s}");
        }
    }
}
