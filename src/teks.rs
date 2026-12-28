//! Isi teks (jam, tanggal, lagu, dll) dan rasterisasinya ke bitmap 8-bit. Hanya jalan saat isinya berubah.
use crate::paket::{akar, Paket};
use ab_glyph::{point, Font, FontVec, PxScale, ScaleFont};
use windows::Win32::{Foundation::SYSTEMTIME, System::SystemInformation::GetLocalTime};

const HARI: [[&str; 7]; 2] = [["Sunday", "Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday"],
    ["Minggu", "Senin", "Selasa", "Rabu", "Kamis", "Jumat", "Sabtu"]];
const BULAN: [[&str; 12]; 2] = [["January", "February", "March", "April", "May", "June", "July", "August", "September", "October", "November", "December"],
    ["Januari", "Februari", "Maret", "April", "Mei", "Juni", "Juli", "Agustus", "September", "Oktober", "November", "Desember"]];

pub fn sekarang() -> SYSTEMTIME { unsafe { GetLocalTime() } }

/// Data untuk placeholder {..} di teks wallpaper.
#[derive(Default, Clone)]
pub struct Info { pub jam24: bool, pub indonesia: bool, pub lagu: String, pub artis: String, pub cpu: u32, pub ram: u32, pub baterai: u32 }

pub fn isi(pola: &str, w: &SYSTEMTIME, i: &Info) -> String {
    let b = i.indonesia as usize;
    let hari = HARI[b][w.wDayOfWeek as usize % 7];
    let bulan = BULAN[b][(w.wMonth as usize + 11) % 12];
    let mut hasil = String::new();
    let mut sisa = pola;
    while let Some(a) = sisa.find('{') {
        let Some(z) = sisa[a..].find('}') else { break };
        hasil += &sisa[..a];
        let k = &sisa[a + 1..a + z];
        hasil += &match k {
            "hari" => hari.into(),
            "HARI" => hari.to_uppercase(),
            "hari_lebar" => hari.to_uppercase().chars().map(String::from).collect::<Vec<_>>().join(" "),
            "tgl" => w.wDay.to_string(),
            "bulan" => bulan[..3].to_uppercase(),
            "bulan_penuh" => bulan.into(),
            "bulan_angka" => format!("{:02}", w.wMonth),
            "tahun" => w.wYear.to_string(),
            "jam" => format!("{:02}", if i.jam24 { w.wHour } else { (w.wHour + 11) % 12 + 1 }),
            "menit" => format!("{:02}", w.wMinute),
            "detik" => format!("{:02}", w.wSecond),
            "ampm" => if w.wHour < 12 { "AM" } else { "PM" }.into(),
            "lagu" => i.lagu.clone(), "artis" => i.artis.clone(),
            "cpu" => i.cpu.to_string(), "ram" => i.ram.to_string(), "baterai" => i.baterai.to_string(),
            _ => sisa[a..=a + z].into(),
        };
        sisa = &sisa[a + z + 1..];
    }
    hasil + sisa
}

pub type Huruf = Vec<Option<FontVec>>;
pub fn muat_font(p: &Paket) -> Huruf {
    let baca = |f: std::path::PathBuf| std::fs::read(f).ok().and_then(|b| FontVec::try_from_vec(b).ok());
    p.teks.iter().map(|t| baca(akar().join("fonts").join(&t.font)).or_else(|| baca(r"C:\Windows\Fonts\segoeuib.ttf".into()))).collect()
}

pub struct Bitmap { pub x: i32, pub y: i32, pub w: i32, pub h: i32, pub data: Vec<u8> }

pub fn gambar(p: &Paket, font: &Huruf, isi: &[String], w: i32, h: i32) -> Option<Bitmap> {
    let mut glif = vec![];
    for ((t, f), isi) in p.teks.iter().zip(font).zip(isi) {
        let Some(f) = f else { continue };
        // Skala dari tinggi huruf kapital, supaya ukuran konsisten antar font.
        let uji = PxScale::from(1000.);
        let kapital = f.outline_glyph(f.glyph_id('H').with_scale(uji)).map_or(700., |g| g.px_bounds().height());
        let skala = PxScale::from(1000. * t.tinggi * h as f32 / kapital);
        let s = f.as_scaled(skala);
        let (mut x, mut lalu, mut baris) = (0., None, vec![]);
        for c in isi.chars().take(200) {
            let id = s.glyph_id(c);
            if let Some(l) = lalu { x += s.kern(l, id); }
            if let Some(o) = f.outline_glyph(id.with_scale_and_position(skala, point(x, 0.))) { baris.push(o); }
            x += s.h_advance(id);
            lalu = Some(id);
        }
        let kiri = baris.iter().map(|g| g.px_bounds().min.x).fold(f32::MAX, f32::min);
        let kanan = baris.iter().map(|g| g.px_bounds().max.x).fold(f32::MIN, f32::max);
        let ox = (t.x * w as f32 - (kiri + kanan) / 2.).round() as i32;
        let oy = ((t.y + t.tinggi / 2.) * h as f32).round() as i32;
        glif.extend(baris.into_iter().map(|g| {
            let b = g.px_bounds();
            (ox + b.min.x as i32, oy + b.min.y as i32, b.width() as i32, b.height() as i32, g)
        }));
    }
    let x0 = glif.iter().map(|g| g.0).min()?.max(0);
    let y0 = glif.iter().map(|g| g.1).min()?.max(0);
    let bw = glif.iter().map(|g| g.0 + g.2).max()?.min(w) - x0;
    let bh = glif.iter().map(|g| g.1 + g.3).max()?.min(h) - y0;
    if bw <= 0 || bh <= 0 { return None; }
    let mut data = vec![0u8; (bw * bh) as usize];
    for (gx, gy, _, _, g) in glif {
        g.draw(|x, y, c| {
            let (x, y) = (gx + x as i32 - x0, gy + y as i32 - y0);
            if x >= 0 && y >= 0 && x < bw && y < bh {
                let d = &mut data[(y * bw + x) as usize];
                *d = (*d).max((c * 255.) as u8);
            }
        });
    }
    Some(Bitmap { x: x0, y: y0, w: bw, h: bh, data })
}

#[cfg(test)]
mod tes {
    use super::*;
    #[test]
    fn format_isi() {
        let mut w = SYSTEMTIME { wYear: 2026, wMonth: 12, wDay: 27, wDayOfWeek: 0, wHour: 0, wMinute: 5, ..Default::default() };
        let mut i = Info { lagu: "A {x}".into(), ..Default::default() };
        assert_eq!(isi("{hari_lebar}", &w, &i), "S U N D A Y");
        assert_eq!(isi("{tgl} {bulan} {tahun} -{jam}:{menit}- {ampm}", &w, &i), "27 DEC 2026 -12:05- AM");
        assert_eq!(isi("{lagu} {ngawur} {", &w, &i), "A {x} {ngawur} {");
        w.wHour = 23;
        assert_eq!(isi("{jam}{ampm}", &w, &i), "11PM");
        (i.jam24, i.indonesia) = (true, true);
        assert_eq!(isi("{jam} {hari} {bulan}", &w, &i), "23 Minggu DES");
    }
}
