//! Pengaturan aplikasi, disimpan sebagai JSON di samping exe.
use crate::paket::akar;
use serde_json::{json, Map, Value};
use std::time::{Duration, Instant};

pub fn bawaan() -> Value {
    json!({
        "umum": { "fps": 30, "skala": 1.0, "efek": true, "jam24": false, "bahasa": "en", "tray": true, "prioritas": "normal", "tema": "gelap" },
        "putar": { "fokus": "jalan", "maksimal": "jeda", "penuh": "jeda", "tidur": "henti", "baterai": "jalan", "audio_lain": "jalan" },
        "aturan": [],
        "audio": { "nyala": true, "volume": 100, "peka": 100 },
        "ikon": { "opasitas": 100, "sembunyi": false },
        "bilah": { "bening": false, "sembunyi": false },
        "hotkey": {},
        "tampilan": { "mode": "per", "aktif": "", "monitor": {}, "bagi": {}, "bisu": {} },
        "profil": {},
        "playlist": { "nyala": false, "item": [], "malam": [], "urutan": "urut", "waktu": "timer", "menit": 30, "pagi": "06:00", "sore": "18:00",
            "sumber": "jam", "saat_jeda": false, "dari_awal": false, "akhir_video": false, "transisi": "memudar", "durasi": 1.0 },
        "playlist_simpan": {},
        "saver": { "nyala": false, "id": null, "menit": 5 },
        "favorit": [], "folder": {}, "prop": {}, "preset": {}
    })
}
/// Pengaturan per wallpaper.
pub fn prop_bawaan() -> Value {
    json!({ "nama": "", "laju": 1.0, "volume": 100, "sejajar": "penuhi", "balik": false, "x": 0.0, "y": 0.0, "zoom": 1.0, "paralaks": 0.0, "piksel": false,
        "warna": "#ffffff", "warna_teks": "", "teks": true, "terang": 0.0, "kontras": 1.0, "saturasi": 1.0, "hue": 0.0, "filter": "", "filter_kuat": 1.0,
        "reaktif": 0.0, "fx": {}, "web": {} })
}

/// Isi `dasar` dengan nilai dari `atas`. Objek digabung, selebihnya diganti.
pub fn gabung(dasar: &mut Value, atas: Value) {
    match (dasar, atas) {
        (Value::Object(d), Value::Object(a)) => for (k, v) in a { gabung(d.entry(k).or_insert(Value::Null), v); },
        (d, a) => *d = a,
    }
}

pub struct Cfg { pub v: Value, kotor: Option<Instant>, pub baca_saja: bool }
impl Cfg {
    pub fn muat() -> Cfg {
        let mut v = bawaan();
        if let Ok(isi) = std::fs::read_to_string(akar().join("setelan.json")) {
            match serde_json::from_str::<Value>(&isi) {
                Ok(j) if j.is_object() => gabung(&mut v, j),
                // Jangan menimpa file rusak tanpa cadangan.
                _ => { let _ = std::fs::copy(akar().join("setelan.json"), akar().join("setelan.rusak.json")); }
            }
        }
        Cfg { v, kotor: None, baca_saja: false }
    }
    pub fn s(&self, p: &str) -> &str { self.v.pointer(p).and_then(Value::as_str).unwrap_or("") }
    pub fn b(&self, p: &str) -> bool { self.v.pointer(p).and_then(Value::as_bool).unwrap_or(false) }
    pub fn f(&self, p: &str) -> f64 { self.v.pointer(p).and_then(Value::as_f64).unwrap_or(0.) }
    pub fn daftar(&self, p: &str) -> Vec<String> {
        self.v.pointer(p).and_then(Value::as_array).into_iter().flatten().filter_map(|v| v.as_str().map(String::from)).collect()
    }
    /// Nilai null menghapus kuncinya.
    pub fn atur(&mut self, jalur: &[String], nilai: Value) {
        let Some((akhir, awal)) = jalur.split_last() else { return };
        let mut v = &mut self.v;
        for k in awal {
            if !v.is_object() { *v = Value::Object(Map::new()); }
            v = v.as_object_mut().unwrap().entry(k.clone()).or_insert(Value::Null);
        }
        if !v.is_object() { *v = Value::Object(Map::new()); }
        let o = v.as_object_mut().unwrap();
        if nilai.is_null() { o.remove(akhir); } else { o.insert(akhir.clone(), nilai); }
        self.tandai();
    }
    pub fn tandai(&mut self) { self.kotor.get_or_insert(Instant::now()); }
    /// Ditunda sebentar, supaya geser slider tidak menulis file berkali-kali.
    pub fn simpan(&mut self, paksa: bool) {
        if self.baca_saja || !self.kotor.is_some_and(|t| paksa || t.elapsed() > Duration::from_secs(1)) { return; }
        self.kotor = None;
        // Tulis ke file sementara dulu, supaya tidak rusak kalau listrik mati di tengah jalan.
        let (t, f) = (akar().join("setelan.json.tmp"), akar().join("setelan.json"));
        if std::fs::write(&t, serde_json::to_string_pretty(&self.v).unwrap_or_default()).is_ok() { let _ = std::fs::rename(t, f); }
    }
    pub fn prop(&self, id: &str) -> Prop {
        let mut v = prop_bawaan();
        if let Some(p) = self.v["prop"].get(id) { gabung(&mut v, p.clone()); }
        Prop::dari(&v, self.b("/umum/efek"))
    }
}

pub const FX: [&str; 12] = ["salju", "hujan", "debu", "kilau", "panas", "air", "cahaya", "kabut", "tetes", "awan", "kilap", "batang"];
/// nama, gain rgb, lift rgb, saturasi
const FILTER: [(&str, [f32; 3], [f32; 3], f32); 16] = [
    ("amber", [1.15, 0.95, 0.65], [0.03, 0.01, 0.], 0.7), ("gugur", [1.12, 0.96, 0.78], [0.02, 0.01, 0.], 1.1),
    ("biru", [0.8, 0.95, 1.2], [0., 0.01, 0.04], 0.9), ("bulan", [0.7, 0.82, 1.1], [0., 0., 0.03], 0.55),
    ("zamrud", [0.78, 1.1, 0.88], [0., 0.02, 0.], 0.9), ("madu", [1.2, 1.02, 0.7], [0.02, 0.01, 0.], 1.0),
    ("fajar", [1.15, 0.92, 0.9], [0.04, 0.01, 0.03], 1.0), ("senja", [1.2, 0.82, 0.75], [0.04, 0., 0.04], 1.15),
    ("sepia", [1.12, 0.98, 0.78], [0.02, 0.01, 0.], 0.15), ("abu", [1., 1., 1.], [0., 0., 0.], 0.),
    ("mendung", [0.92, 0.96, 1.0], [0.04, 0.04, 0.05], 0.6), ("cerah", [1.08, 1.08, 1.08], [-0.02, -0.02, -0.02], 1.5),
    ("bayangan", [0.95, 0.95, 0.95], [0.07, 0.07, 0.08], 0.95), ("racun", [0.8, 1.2, 0.6], [0., 0.02, 0.], 0.8),
    ("gurun", [1.2, 1.0, 0.72], [0.03, 0.02, 0.], 0.75), ("neon", [1.12, 0.85, 1.22], [0.02, 0., 0.05], 1.35)];

#[derive(Clone, PartialEq)]
pub struct Prop {
    pub laju: f32, pub volume: f32, pub sejajar: f32, pub balik: bool, pub x: f32, pub y: f32, pub zoom: f32, pub paralaks: f32, pub piksel: bool,
    pub rona: [f32; 4], pub warna_teks: Option<[f32; 4]>, pub teks: bool, pub nada: [f32; 4], pub gain: [f32; 4], pub lift: [f32; 4], pub reaktif: f32,
    pub fx: [[f32; 4]; 12], pub fxw: [[f32; 4]; 12],
    /// #define untuk shader: hanya efek yang menyala yang ikut dikompilasi.
    pub define: String,
}
impl Prop {
    pub fn dari(v: &Value, efek: bool) -> Prop {
        let f = |k: &str, a: f64, b: f64, d: f64| v[k].as_f64().unwrap_or(d).clamp(a, b) as f32;
        let warna = |v: &Value| v.as_str().and_then(|s| crate::paket::warna(s).ok());
        let nada = [f("terang", -1., 1., 0.), f("kontras", 0., 3., 1.), f("saturasi", 0., 3., 1.), f("hue", -180., 180., 0.).to_radians()];
        let (mut gain, mut lift) = ([1.; 4], [0.; 4]);
        if let Some(x) = FILTER.iter().find(|x| Some(x.0) == v["filter"].as_str()) {
            gain = [x.1[0], x.1[1], x.1[2], x.3];
            lift = [x.2[0], x.2[1], x.2[2], f("filter_kuat", 0., 1., 1.)];
        }
        let mut define = String::new();
        if nada != [0., 1., 1., 0.] || lift[3] > 0. { define += "#define NADA\n"; }
        let (mut fx, mut fxw) = ([[0.; 4]; 12], [[1.; 4]; 12]);
        for (i, nama) in FX.iter().enumerate() {
            let e = &v["fx"][nama];
            if !efek || !e["nyala"].as_bool().unwrap_or(false) { continue; }
            let g = |k: &str, d: f64| e[k].as_f64().unwrap_or(d) as f32;
            fx[i] = [g("kuat", 0.5).clamp(0., 1.), g("laju", 1.).clamp(0., 4.), g("ukuran", 1.).clamp(0.2, 5.), 0.];
            fxw[i] = warna(&e["warna"]).unwrap_or([1.; 4]);
            define += &format!("#define FX_{}\n", nama.to_uppercase());
        }
        Prop { laju: f("laju", 0., 4., 1.), volume: f("volume", 0., 100., 100.) / 100., balik: v["balik"].as_bool().unwrap_or(false),
            sejajar: match v["sejajar"].as_str() { Some("muat") => 1., Some("tarik") => 2., Some("tengah") => 3., _ => 0. },
            x: f("x", -1., 1., 0.), y: f("y", -1., 1., 0.), zoom: f("zoom", 0.1, 10., 1.), paralaks: f("paralaks", 0., 2., 0.), piksel: v["piksel"].as_bool().unwrap_or(false),
            rona: warna(&v["warna"]).unwrap_or([1.; 4]), warna_teks: warna(&v["warna_teks"]), teks: v["teks"].as_bool().unwrap_or(true),
            nada, gain, lift, reaktif: f("reaktif", 0., 2., 0.), fx, fxw, define }
    }
    pub fn perlu_suara(&self) -> bool { self.reaktif > 0. || self.fx[11][0] > 0. }
}

#[cfg(test)]
mod tes {
    use super::*;
    #[test]
    fn atur_dan_prop() {
        let mut c = Cfg { v: bawaan(), kotor: None, baca_saja: true };
        let j = |s: &str| s.split('/').map(String::from).collect::<Vec<_>>();
        assert!(c.prop("x").define.is_empty());
        c.atur(&j("prop/x/fx/salju"), json!({"nyala": true, "kuat": 9}));
        c.atur(&j("prop/x/filter"), json!("sepia"));
        let p = c.prop("x");
        assert!(p.define.contains("FX_SALJU") && p.define.contains("NADA") && p.fx[0][0] == 1.);
        c.atur(&j("umum/efek"), json!(false));
        assert!(!c.prop("x").define.contains("FX_"));
        c.atur(&j("prop/x"), Value::Null);
        assert!(c.v["prop"].as_object().unwrap().is_empty());
        // Tipe yang salah di file tidak boleh membuat panik.
        c.atur(&j("prop/x/zoom"), json!("ngawur"));
        assert_eq!(c.prop("x").zoom, 1.);
    }
}
