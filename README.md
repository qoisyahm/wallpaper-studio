# Wallpaper Studio

A light live wallpaper app for Windows 11, written in Rust and Direct3D 11. Free and open source.

![The built-in Waves wallpaper](docs/preview.png)

I made this for my own laptop because I wanted moving wallpapers without paying for an app or feeling it slow things down. It does what I need, so I am sharing it in case it helps you too.

> Made and tested on one Windows 11 laptop. The app's interface is in Indonesian for now. Bug reports are welcome.

## Get started

1. Download the zip from the **Releases** page and extract it to a folder you want to keep.
2. Open `Wallpaper Studio.exe`.
3. Pick a wallpaper in the gallery, or drag your own file into it.

Closing the gallery keeps the wallpaper running in the tray. Right-click the tray icon to quit. Windows may warn about an unknown app the first time, because the app is not code-signed.

## Features

- **Wallpapers**: images, videos, web pages (`.html` or a link), and animated waves you can recolour and reshape in the editor. You can also write your own HLSL shader.
- **Text**: day, date, clock, current song, CPU, RAM and battery, with your own fonts.
- **Saves power**: pauses when an app covers the desktop, and can stop on battery or for the apps you choose. The built-in waves run at 30 FPS by default.
- **Playlists**: by timer, time of day or Windows theme, with transitions.
- **More**: several monitors, hotkeys, colour filters, mouse parallax, music reaction and a screensaver.
- **Taskbar (off by default)**: a transparent taskbar, and auto-hide on any side of the screen, not just the bottom.

On my laptop the built-in waves use about 60 MB of RAM and a few percent of one CPU core while moving.

### Before you turn on the taskbar options

They load a small DLL into Windows Explorer. A Windows update can break this, and Explorer may restart. Some anti-cheat software may not like it either, so leave both options off if you are unsure. Turning them off, or quitting the app, puts the taskbar back.

## Wallpaper Engine files

Video and web projects can be imported through their `project.json`. Scene projects (`scene.pkg`) and application wallpapers are not supported. Only import wallpapers you are allowed to use.

Wallpaper Studio is not affiliated with Wallpaper Engine.

## Make a variation

Copy [`src/waves.wallpaper`](src/waves.wallpaper), change the colours, curves or text, and drag it into the gallery. A `[shader]` section accepts HLSL `float3 latar(float2 uv, float2 p)`.

Extra text looks like `teks = x, y, height, font, content`, where the content can use
`{hari} {tgl} {bulan} {tahun} {jam} {menit} {detik} {ampm} {lagu} {artis} {cpu} {ram} {baterai}`.

## Build

You need Rust with the `stable-x86_64-pc-windows-gnu` toolchain, and `windres` from MSYS2 on your PATH.

```powershell
.\build.ps1
```

The result is in `dist`. Technical notes, in Indonesian, are in [docs/TEKNIS.md](docs/TEKNIS.md).

## License

[MIT](LICENSE)
