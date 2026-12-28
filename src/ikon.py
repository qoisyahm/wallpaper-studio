"""Membuat src/ikon.ico: huruf W dari pita terlipat, putih dan abu, bertepi hitam tipis, latar transparan."""
import os
from PIL import Image, ImageDraw

def gambar(n, lengkung=1.0):
    s = 8; N = n * s
    im = Image.new('RGBA', (N, N), (0, 0, 0, 0)); d = ImageDraw.Draw(im)
    lebar, atas, bawah, kiri, langkah = 0.225, 0.17, 0.83, 0.045, 0.171
    tepi = max(0.016, 0.55 / n) * N
    def pita(i):
        a, b = kiri + i * langkah, kiri + (i + 1) * langkah
        if i % 2: a, b = b, a          # i ganjil: naik ke kanan
        kiri_, kanan = [], []
        for k in range(101):
            t = k / 100; h = t * t * (3 - 2 * t); u = t + (h - t) * lengkung
            x = (a + (b - a) * u)
            y = (atas + (bawah - atas) * t) * N
            kiri_.append((x * N, y)); kanan.append(((x + lebar) * N, y))
        return kiri_ + kanan[::-1]
    p = [pita(i) for i in range(4)]
    for q in p: d.line(q + q[:2], fill=(12, 12, 12, 255), width=round(tepi * 2), joint='curve')
    for i, warna in ((1, 118), (3, 118), (0, 255), (2, 255)):
        d.polygon(p[i], fill=(warna,) * 3 + (255,))
    return im.resize((n, n), Image.LANCZOS)

if __name__ == '__main__':
    di = os.path.dirname(os.path.abspath(__file__))
    u = [256, 128, 64, 48, 32, 24, 20, 16]; g = [gambar(n) for n in u]
    g[0].save(os.path.join(di, 'ikon.ico'), sizes=[(n, n) for n in u], append_images=g[1:])
