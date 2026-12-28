# Build ke dist\Wallpaper Studio.exe. Folder target ditaruh di luar OneDrive supaya tidak ikut ter-sync.
$ErrorActionPreference = 'Stop'
$target = Join-Path $env:USERPROFILE '.cargo\target-wallpaper-studio'
Push-Location $PSScriptRoot
try {
    cargo build --release --target-dir $target
    if ($LASTEXITCODE -ne 0) { throw 'cargo build gagal' }
    New-Item -ItemType Directory -Force dist, dist\fonts, dist\wallpapers | Out-Null
    Copy-Item "$target\release\wallpaper-studio.exe" 'dist\Wallpaper Studio.exe' -Force
    # Komponen taskbar transparan. Explorer mengunci DLL yang sedang dipakai, jadi tiap versi punya nama sendiri.
    Push-Location taskbar
    try { cargo build --release --lib --target-dir "$target-taskbar"; if ($LASTEXITCODE -ne 0) { throw 'cargo build taskbar gagal' } } finally { Pop-Location }
    $baru = "$target-taskbar\release\taskbar.dll"
    $nama = "taskbar-$((Get-FileHash $baru).Hash.Substring(0, 8).ToLower()).dll"
    # Versi lama yang masih dipakai Explorer tidak bisa dihapus; dibersihkan di build berikutnya.
    Get-ChildItem dist -Filter 'taskbar*' | Where-Object { $_.Extension -ne '.log' -and $_.Name -ne $nama } | Remove-Item -Force -ErrorAction SilentlyContinue
    if (-not (Test-Path "dist\$nama")) { Copy-Item $baru "dist\$nama" }
    (Get-Item "dist\$nama").LastWriteTime = Get-Date
    # Loader kecil untuk WebView2 (Edge), dipakai galeri dan wallpaper web.
    $loader = Get-ChildItem "$target\release\build\webview2-com-sys*" -Recurse -Filter WebView2Loader.dll | Where-Object FullName -match 'x64' | Select-Object -First 1
    Copy-Item $loader.FullName dist\ -Force
} finally { Pop-Location }
