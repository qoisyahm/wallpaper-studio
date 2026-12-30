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
pub struct Teks { pub kunci: String, pub x: f32, pub y: f32, pub tinggi: f32, pub font: String, pub warna: Option<[f32; 4]>, pub opasitas: f32, pub isi: String }
/// Gambar transparan. x, y adalah titik tengahnya, tinggi relatif ke tinggi layar.
#[derive(Clone, Debug, PartialEq)]
pub struct Foto { pub x: f32, pub y: f32, pub tinggi: f32, pub opasitas: f32, pub bayangan: f32, pub balik: bool, pub file: String }
#[derive(Clone, Debug, PartialEq)]
pub struct Suara { pub gaya: usize, pub x: f32, pub y: f32, pub lebar: f32, pub tinggi: f32, pub jumlah: f32, pub tebal: f32, pub opasitas: f32, pub warna: [f32; 4] }
const GAYA: [&str; 4] = ["batang", "tengah", "garis", "lingkaran"];
#[derive(Clone, Debug, PartialEq)]
pub enum Lapis { Teks(Teks), Foto(Foto), Suara(Suara) }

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
    /// Dari yang paling belakang ke paling depan, sesuai urutan baris di file.
    pub lapis: Vec<Lapis>,
    /// Latar warna polos atau gradasi, memakai warna lapisan 3.
    pub polos: bool,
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
/// Angka dalam batas, supaya file yang aneh tidak membuat tekstur raksasa.
fn batas(s: &str, a: f32, b: f32) -> Result<f32, String> {
    let v = angka(s)?;
    if (a..=b).contains(&v) { Ok(v) } else { Err(format!("angka harus {a} sampai {b}: {}", s.trim())) }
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
        if self.web.is_some() { "web" } else if self.video.is_some() { "video" } else if self.gambar.is_some() { "gambar" } else if self.polos { "polos" } else { "gelombang" }
    }
    /// Semua file dan folder milik paket ini di folder wallpapers.
    pub fn berkas(&self) -> Vec<String> {
        let web = self.web.as_ref().filter(|w| !w.starts_with("http")).and_then(|w| w.split('/').next()).map(String::from);
        let foto = self.lapis.iter().filter_map(|l| match l { Lapis::Foto(f) => Some(f.file.clone()), _ => None });
        let mut v = vec![];
        for f in [Some(self.id.clone()), self.gambar.clone(), self.video.clone(), web].into_iter().flatten().chain(foto) { if !v.contains(&f) { v.push(f); } }
        v
    }
    pub fn teks(&self) -> impl Iterator<Item = &Teks> { self.lapis.iter().filter_map(|l| match l { Lapis::Teks(t) => Some(t), _ => None }) }
    pub fn bersuara(&self) -> bool { self.lapis.iter().any(|l| matches!(l, Lapis::Suara(_))) || self.shader.as_ref().is_some_and(|s| s.contains("suara") || s.contains("spektrum") || s.contains("pita(")) }
    /// Tulis teks bawaan yang diwarisi secara eksplisit, supaya editor bisa menampilkan dan mengurutkan semuanya.
    pub fn lengkap(isi: &str) -> String {
        let Ok(p) = Paket::baca("x.wallpaper", isi) else { return isi.into() };
        let (atas, sisa) = isi.split_once(PEMISAH_SHADER).map_or((isi, None), |(a, s)| (a, Some(s)));
        let kunci = |b: &str| b.split_once('=').map(|(k, _)| k.trim().to_string()).unwrap_or_default();
        let mut v: Vec<String> = atas.trim_start_matches('\u{feff}').trim_end().lines().map(String::from).collect();
        let warisan: Vec<String> = bawaan().split(PEMISAH_SHADER).next().unwrap_or("").lines()
            .filter(|b| { let k = kunci(b); p.teks().any(|t| t.kunci == k) && !v.iter().any(|b| kunci(b) == k) && k != "teks" }).map(String::from)
            // Yang memang tidak ada juga ditulis, supaya tidak muncul sendiri saat latar video diganti.
            .chain(["hari", "tanggal", "jam"].iter().filter(|k| !v.iter().any(|b| kunci(b) == **k) && !p.teks().any(|t| t.kunci == **k)).map(|k| format!("{k} = tidak"))).collect();
        // Yang diwarisi selalu paling belakang.
        let i = v.iter().position(|b| ["hari", "tanggal", "jam", "teks", "foto", "suara"].contains(&kunci(b).as_str())).unwrap_or(v.len());
        v.splice(i..i, warisan);
        v.join("\n") + "\n" + &sisa.map(|s| format!("\n{PEMISAH_SHADER}{s}")).unwrap_or_default()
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
                warna_teks: [1.; 4], lapis: vec![], polos: false, gambar: None, video: None, web: None, pratinjau: None, shader: None }
        } else {
            let mut p = Paket::baca("", bawaan())?;
            p.id = id.into();
            p.nama = Path::new(id).file_stem().unwrap_or_default().to_string_lossy().into();
            p
        };
        p.shader = shader;
        // Video dan web mulai tanpa jam bawaan dan tanpa riak.
        let ada = |n: &str| atas.lines().any(|b| b.split_once('=').is_some_and(|(k, _)| k.trim() == n));
        if ada("video") || ada("web") { p.lapis.clear(); p.gelombang[0] = 0.; }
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
                "video" => { p.video = Some(nama_file(v)?); }
                "web" => { p.web = Some(alamat(v)?); }
                "latar" => { let (a, b) = v.split_once(',').unwrap_or((v, v)); (p.warna[4], p.warna[5]) = (warna(a)?, warna(b)?); p.polos = true; }
                "pratinjau" => p.pratinjau = Some(alamat(v)?),
                "hari" | "tanggal" | "jam" | "teks" => {
                    if k != "teks" { p.lapis.retain(|l| !matches!(l, Lapis::Teks(t) if t.kunci == k)); }
                    if v == "tidak" { continue; }
                    let b: Vec<_> = v.splitn(5, ',').collect();
                    if b.len() < 4 || (k == "teks" && b.len() < 5) { return Err(format!("{k}: butuh x, y, tinggi, font{}", if k == "teks" { ", isi" } else { "" })); }
                    let tinggi = angka(b[2])?;
                    if !(0.001..=0.5).contains(&tinggi) { return Err(format!("{k}: tinggi huruf harus 0.001 sampai 0.5")); }
                    let isi = b.get(4).map(|s| s.trim()).unwrap_or(match k { "hari" => "{hari_lebar}", "tanggal" => "{tgl} {bulan} {tahun}", _ => "-{jam}:{menit}-" });
                    // Setelah nama font boleh ada warna dan opasitas sendiri: "font.ttf #ffcc00 60%".
                    let (mut font, mut warna_t, mut opasitas) = (b[3].trim(), None, 1.);
                    while let Some((a, z)) = font.rsplit_once(' ') {
                        if let (true, Ok(w)) = (z.starts_with('#'), warna(z)) { warna_t = Some(w); }
                        else if let Some(Ok(o)) = z.strip_suffix('%').map(|o| batas(o, 0., 100.)) { opasitas = o / 100.; }
                        else { break; }
                        font = a.trim_end();
                    }
                    p.lapis.push(Lapis::Teks(Teks { kunci: k.into(), x: angka(b[0])?, y: angka(b[1])?, tinggi, font: nama_file(font)?, warna: warna_t, opasitas, isi: isi.into() }));
                }
                "foto" => {
                    let b: Vec<_> = v.splitn(7, ',').collect();
                    if b.len() < 7 { return Err("foto: butuh x, y, tinggi, opasitas, bayangan, balik, file".into()); }
                    p.lapis.push(Lapis::Foto(Foto { x: angka(b[0])?, y: angka(b[1])?, tinggi: batas(b[2], 0.01, 4.)?, opasitas: batas(b[3], 0., 1.)?, bayangan: batas(b[4], 0., 1.)?, balik: angka(b[5])? > 0., file: nama_file(b[6])? }));
                }
                "suara" => {
                    let b: Vec<_> = v.split(',').collect();
                    if b.len() != 9 { return Err("suara: butuh gaya, x, y, lebar, tinggi, jumlah, tebal, opasitas, warna".into()); }
                    let gaya = GAYA.iter().position(|g| *g == b[0].trim()).ok_or(format!("suara: gaya harus {}", GAYA.join(", ")))?;
                    p.lapis.push(Lapis::Suara(Suara { gaya, x: angka(b[1])?, y: angka(b[2])?, lebar: batas(b[3], 0.01, 4.)?, tinggi: batas(b[4], 0.01, 4.)?,
                        jumlah: batas(b[5], 1., 256.)?.round(), tebal: batas(b[6], 0.01, 1.)?, opasitas: batas(b[7], 0., 1.)?, warna: warna(b[8])? }));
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

/// Salin satu gambar atau video ke folder wallpapers dan kembalikan nama barunya.
pub fn simpan_berkas(asal: &Path) -> Result<String, String> {
    fs::create_dir_all(folder_wallpaper()).map_err(salah)?;
    let t = nama_bebas(&folder_wallpaper(), asal, &ekstensi(asal));
    fs::copy(asal, &t).map_err(salah)?;
    Ok(nama(&t))
}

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
            // Nama file bisa berubah karena bentrok, jadi barisnya ditulis ulang. Shader dibiarkan.
            let (atas, sisa) = isi.split_once(PEMISAH_SHADER).map_or((isi.clone(), String::new()), |(a, s)| (a.into(), format!("{PEMISAH_SHADER}{s}")));
            let mut sudah = std::collections::HashMap::new();
            let mut baru = vec![];
            for b in atas.lines() {
                let (k, v) = b.split_once('=').map_or(("", ""), |(k, v)| (k.trim(), v.trim()));
                let awal = match k { "gambar" | "video" | "bentuk" => "", "foto" => &v[..v.match_indices(',').nth(5).map_or(0, |(i, _)| i + 1)], _ => { baru.push(b.to_string()); continue; } };
                let f = v[awal.len()..].trim().to_string();
                if !sudah.contains_key(&f) { sudah.insert(f.clone(), simpan_berkas(&folder_asal.join(&f))?); }
                baru.push(format!("{k} = {awal} {}", sudah[&f]));
            }
            isi = baru.join("\n") + "\n" + &sisa;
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
        assert!(b.lapis.len() == 2 && b.lapis[0] == a.lapis[0] && b.shader.is_some());
        let c = Paket::baca("c.wallpaper", "teks = 0.5, 0.7, 0.02, a.ttf, Halo, {lagu}\njam = 0.1, 0.1, 0.05, b.ttf").unwrap();
        let t: Vec<_> = c.teks().collect();
        assert_eq!((t.len(), t[2].isi.as_str(), t[3].x, t[3].isi.as_str()), (4, "Halo, {lagu}", 0.1, "-{jam}:{menit}-"));
        let v = Paket::baca("v.wallpaper", "video = a.mp4").unwrap();
        assert!(v.lapis.is_empty() && v.jenis() == "video" && v.berkas() == ["v.wallpaper", "a.mp4"]);
    }
    #[test]
    fn lapisan() {
        let isi = "latar = #3a3a3a\nhari = tidak\ntanggal = tidak\njam = 0.5, 0.35, 0.2, a b.ttf #6b706b 80%, {jam}:{menit}\nsuara = tengah, 0.5, 0.6, 1, 0.1, 80, 0.2, 0.5, #ffffff\nfoto = 0.5, 0.6, 0.4, 1, 0.8, 0, mobil, merah.png\n";
        let p = Paket::baca("m.wallpaper", isi).unwrap();
        assert_eq!((p.jenis(), p.lapis.len(), p.berkas()), ("polos", 3, vec!["m.wallpaper".to_string(), "mobil, merah.png".into()]));
        assert!(matches!(&p.lapis[0], Lapis::Teks(t) if t.font == "a b.ttf" && t.opasitas == 0.8 && t.warna.is_some() && t.isi == "{jam}:{menit}"));
        assert!(matches!(&p.lapis[2], Lapis::Foto(f) if f.tinggi == 0.4 && !f.balik) && p.bersuara());
        assert_eq!(Paket::lengkap(isi), isi);
        // Jam yang ditulis sebelum baris video tidak ikut terhapus.
        assert_eq!(Paket::baca("v.wallpaper", "jam = 0,0,0.1,a.ttf\nvideo = a.mp4").unwrap().lapis.len(), 1);
        let l = Paket::lengkap("nama = x\nfoto = 0.5, 0.6, 0.4, 1, 0, 0, a.png\n[shader]\nfloat3 x;");
        let q = Paket::baca("x.wallpaper", &l).unwrap();
        assert!(l.find("jam =").unwrap() < l.find("foto =").unwrap() && q.lapis.len() == 4 && q.shader.as_deref() == Some("\nfloat3 x;"), "{l}");
    }
    #[test]
    fn impor_menyalin_semua_gambar() {
        let asal = std::env::temp_dir().join(format!("studio-uji-{}", std::process::id()));
        fs::create_dir_all(&asal).unwrap();
        fs::write(asal.join("a, b.png"), "x").unwrap();
        let f = asal.join("Mobil.wallpaper");
        fs::write(&f, "latar = #000000\nfoto = 0.5, 0.6, 0.4, 1, 0, 0, a, b.png\nfoto = 0.1, 0.6, 0.4, 1, 0, 0, a, b.png\n[shader]\nfoto = 1").unwrap();
        let id: Vec<String> = (0..2).map(|_| impor(&f, |_, _| Ok(())).unwrap().unwrap()).collect();
        let p: Vec<Paket> = id.iter().map(|i| Paket::baca(i, &fs::read_to_string(folder_wallpaper().join(i)).unwrap()).unwrap()).collect();
        let b: Vec<Vec<String>> = p.iter().map(|p| p.berkas()).collect();
        let ada = b.iter().flatten().all(|f| folder_wallpaper().join(f).exists());
        for f in b.iter().flatten() { let _ = fs::remove_file(folder_wallpaper().join(f)); }
        let _ = fs::remove_dir_all(&asal);
        assert!(ada && b[0].len() == 2 && b[0][1] != b[1][1] && p[0].lapis.len() == p[1].lapis.len(), "{b:?}");
        assert_eq!(p[0].shader.as_deref(), Some("\nfoto = 1"));
    }
    #[test]
    fn tolak_yang_salah() {
        for s in ["gambar=../x.png", "gambar=C:x.png", "lapisan1=merah", "gelombang=1,2", "ngawur=1", "jam=0,0,9,a.ttf", "teks=0,0,0.1,a.ttf", "web=../a.html", "web=file:///c:/a", "web=a//b", "foto=0,0,1,1,0,0,../a.png", "foto=0,0,99,1,0,0,a.png", "suara=apa,0,0,1,1,9,1,1,#ffffff"] {
            assert!(Paket::baca("x.wallpaper", s).is_err(), "{s}");
        }
    }
}
