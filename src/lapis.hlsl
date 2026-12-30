// Lapisan di atas latar: teks, gambar transparan, dan gelombang suara. Satu persegi per lapisan.
cbuffer Lapis : register(b0) {
    float4 kotak;   // x, y, lebar, tinggi isi (piksel kanvas)
    float4 layar;   // lebar, tinggi jendela, asal x, y
    float4 warna;   // rgb, opasitas
    float4 a;       // jenis (0 teks, 1 gambar, 2 suara), gaya/balik, jumlah/bayangan, tebal
    float4 b;       // batas isi gambar yang tidak transparan: kiri, kanan, bawah
    float4 spektrum[16];
};
Texture2D isi : register(t0);
SamplerState samp : register(s0);
struct Titik { float4 pos : SV_Position; float2 uv : TEXCOORD0; };

Titik vs(uint id : SV_VertexID) {
    float2 uv = float2(id & 1, id >> 1);
    // Bayangan gambar sedikit keluar dari kotaknya.
    if (a.x == 1 && a.z > 0) uv = lerp(float2(-0.2, 0), float2(1.2, 1.15), uv);
    float2 p = (kotak.xy + uv * kotak.zw - layar.zw) / layar.xy;
    Titik t; t.uv = uv; t.pos = float4(p.x * 2 - 1, 1 - p.y * 2, 0, 1);
    return t;
}

float satu(int i) { i = clamp(i, 0, 63); return spektrum[(uint)i / 4][(uint)i % 4]; }
float pita(float u) { u = saturate(u) * 63; return saturate(lerp(satu((int)u), satu((int)u + 1), smoothstep(0, 1, frac(u)))); }

float suara(float2 uv) {
    float2 px = uv * kotak.zw;
    float n = a.z;
    if (a.y == 2) {     // garis
        float d = 1 / kotak.z, h = 1 - pita(uv.x) * 0.92 - 0.04;
        float m = (pita(uv.x - d * 2) - pita(uv.x + d * 2)) * 0.92 * kotak.w / 4;
        float jarak = abs(uv.y - h) * kotak.w / sqrt(1 + m * m);
        return saturate(1 + a.w * 8 - jarak);
    }
    if (a.y == 3) {     // lingkaran, kiri dan kanan bercermin
        float2 q = px - kotak.zw / 2;
        float r = length(q), R = kotak.w / 2, dalam = R * 0.62;
        float s = atan2(q.x, -q.y) / 6.2831853 + 0.5, i = floor(s * n);
        float v = pita(abs((i + 0.5) / n * 2 - 1));
        float x = abs(frac(s * n) - 0.5) * 6.2831853 * r / n, l = 6.2831853 * dalam / n * a.w / 2;
        return saturate(l + 0.5 - x) * saturate(r - dalam + 0.5) * saturate(dalam + 2 + v * (R - dalam - 2) - r + 0.5);
    }
    float w = kotak.z / n, i = min(floor(px.x / w), n - 1);
    float v = max(pita((i + 0.5) / n) * kotak.w, 2);
    float x = abs(px.x - (i + 0.5) * w), l = max(w * a.w, 1) / 2;
    float y = a.y == 1 ? v / 2 - abs(px.y - kotak.w / 2) : px.y - (kotak.w - v);   // tengah, atau dari bawah
    return saturate(l + 0.5 - x) * saturate(y + 0.5);
}

// Keluaran premultiplied.
float4 ps(Titik t) : SV_Target {
    float2 uv = t.uv;
    if (a.x == 0) return float4(warna.rgb, 1) * isi.Load(int3(uv * kotak.zw, 0)).r * warna.a;
    if (a.x == 2) return float4(warna.rgb, 1) * suara(uv) * warna.a;
    if (a.y > 0) uv.x = 1 - uv.x;
    float4 c = all(abs(uv - 0.5) <= 0.5) ? isi.Sample(samp, uv) : 0;
    if (a.z > 0) {
        float lebar = b.y - b.x;
        float2 q = (uv - float2((b.x + b.y) / 2, b.z - 0.015)) / float2(lebar * 0.56, lebar * 0.05 * kotak.z / kotak.w);
        c.a += (1 - c.a) * a.z * pow(saturate(1 - length(q)), 0.8);
    }
    return c * warna.a;
}
