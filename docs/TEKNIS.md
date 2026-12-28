# Catatan teknis

## Susunan kode

| File | Isi |
| --- | --- |
| `main.rs` | jendela, antrean aksi, loop utama |
| `app.rs` | layar, aturan putar, playlist, hotkey |
| `ui.rs`, `galeri.html` | galeri dan perintahnya |
| `render.rs`, `*.hlsl` | gambar, efek, transisi |
| `video.rs`, `audio.rs`, `web.rs`, `teks.rs` | sumber isi |
| `paket.rs`, `cfg.rs` | format wallpaper dan pengaturan |
| `desktop.rs`, `sistem.rs` | urusan Windows |

## Taskbar transparan

`taskbar/` adalah DLL kecil yang dimuat Explorer lewat XAML Diagnostics. Isinya menyetel Opacity latar taskbar ke 0, dan mengembalikannya saat Wallpaper Studio berhenti. Catatannya ada di `dist/taskbar-*.log`. Nyalakan atau matikan lewat Pengaturan > Desktop > Taskbar transparan.

### Sembunyi otomatis

Windows 11 cuma mau menyembunyikan taskbar yang posisinya di bawah. Dengan Pengaturan > Desktop > "Sembunyikan taskbar", DLL yang sama menggeser taskbar keluar layar di sisi mana pun, dan `src/bilah.rs` menentukan kapan muncul (kursor di tepi, menu Start, atau panel Windows terbuka). Kalau auto-hide bawaan Windows sedang aktif, Windows yang mengurus.

- Selama Start atau pencarian terbuka, dan sejak tombol Windows atau taskbar ditekan, area kerja disisakan setebal taskbar, supaya Start dan pencarian tidak menutupi ikon.
- Area kerja diubah dari Wallpaper Studio tanpa WM_SETTINGCHANGE. Kalau diumumkan, Explorer memasang lagi versinya.
- Selama aplikasi layar penuh ada di depan, taskbar tidak disentuh.
- Semua kembali seperti semula saat fitur dimatikan atau Wallpaper Studio berhenti, termasuk kalau mati paksa.
- Gerakannya meniru auto-hide bawaan Windows (diukur per frame): kecepatan rata, 200 ms muncul, 400 ms sembunyi, satu langkah tiap frame layar lewat DwmFlush.
- DLL dipasang sekali per sesi Explorer. Saat Wallpaper Studio berhenti ia memulihkan taskbar lalu tidur, dan disambung lagi lewat WM_SAMBUNG. Memasang versi baru di Explorer yang sudah berisi versi lama bisa membuat Explorer crash, jadi saat mengembangkan DLL ini mulai ulang Explorer dulu.
- Explorer tidak pernah melepas DLL, jadi tiap build bernama `taskbar-<hash>.dll`.
