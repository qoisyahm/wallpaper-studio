cbuffer Data : register(b0) {
    float2 res; float t; float waktu;   // t = waktu x kecepatan gelombang; waktu = detik, berulang tiap jam
    float2 asal; float2 tetikus;        // offset piksel (mode bentang); kursor -1..1
    float4 warna[6];      // lapisan1 atas/bawah, lapisan2 atas/bawah, lapisan3 atas/bawah
    float4 lengkung[2];   // tengah, amplitudo, kecuraman, x
    float4 gelombang;         // tinggi riak, kerapatan, kecepatan, bayangan
    float4 kotakTeks;     // x, y, lebar, tinggi (piksel)
    float4 warnaTeks;
    float4 rona;          // warna pengali
    float4 nada;          // terang, kontras, saturasi, geser hue
    float4 gain; float4 lift;           // filter gambar; gain.a = saturasi, lift.a = kekuatan
    float4 letak;         // zoom, x, y, paralaks
    float4 sumber;        // lebar, tinggi gambar/video; mode sejajar; balik
    float4 suara;         // bass, tengah, tinggi, rata-rata (0..1)
    float4 fx[12];        // kekuatan, laju, ukuran, -
    float4 fxw[12];       // warna
    float4 spektrum[16];  // 64 pita
};
Texture2D gambar : register(t0);
Texture2D<float> teks : register(t1);
SamplerState samp : register(s0);

// Tiap wallpaper mengisi fungsi ini. uv 0..1; p.x sudah dikali rasio layar dan 0 di tengah.
// t berulang tiap 200 pi: kalikan hanya dengan kelipatan 0.01.
float3 latar(float2 uv, float2 p);

float acak(float2 p) { p = frac(p * float2(123.34, 456.21)); p += dot(p, p + 45.32); return frac(p.x * p.y); }
float derau(float2 p) {
    float2 i = floor(p), f = frac(p); f = f * f * (3 - 2 * f);
    return lerp(lerp(acak(i), acak(i + float2(1, 0)), f.x), lerp(acak(i + float2(0, 1)), acak(i + 1), f.x), f.y);
}
float kabut(float2 p) { return derau(p) * 0.5 + derau(p * 2.03 + 7) * 0.3 + derau(p * 4.1 + 3) * 0.2; }
float pita(uint i) { return spektrum[i / 4][i % 4]; }

// Butiran melayang dalam kisi: salju, debu, kilau.
float butir(float2 p, float2 arus, float ukuran, float jumlah, float goyang) {
    float a = 0;
    for (int i = 0; i < 4; i++) {
        float2 q = (p - arus * waktu * (1 - i * 0.18)) * (6 + i * 4) / ukuran + i * 17.3;
        float2 id = floor(q); float r = acak(id + i * 31);
        float2 c = 0.5 + 0.3 * float2(sin(waktu * goyang + r * 40), cos(waktu * goyang * 0.8 + r * 23));
        a += step(r, jumlah) * smoothstep(0.12, 0.02, length(frac(q) - c)) * (1 - i * 0.2);
    }
    return a;
}

float4 vs(uint id : SV_VertexID) : SV_Position {
    return float4(id == 1 ? 3 : -1, id == 2 ? -3 : 1, 0, 1);
}
float4 ps(float4 pos : SV_Position) : SV_Target {
    float2 px = pos.xy + asal, uv = px / res, s = uv;
    float rasio = res.x / res.y;
    if (sumber.w > 0) uv.x = 1 - uv.x;
    uv = (uv - 0.5) / letak.x + 0.5 - letak.yz + tetikus * letak.w * 0.03;
#ifdef FX_PANAS
    uv += fx[4].x * 0.012 * (float2(derau(float2(s.x * 30, s.y * 18 + waktu * 3 * fx[4].y) / fx[4].z), derau(float2(s.x * 26 + 9, s.y * 20 + waktu * 2.6 * fx[4].y) / fx[4].z)) - 0.5) * s.y;
#endif
#ifdef FX_AIR
    uv += fx[5].x * 0.012 * float2(sin(s.y * 22 / fx[5].z + waktu * 1.6 * fx[5].y), cos(s.x * 18 / fx[5].z + waktu * 1.3 * fx[5].y));
#endif
#ifdef FX_AWAN
    uv += fx[9].x * 0.05 * (float2(kabut(s * 3 / fx[9].z + waktu * 0.06 * fx[9].y), kabut(s * 3 / fx[9].z + 9 - waktu * 0.05 * fx[9].y)) - 0.5);
#endif
#ifdef FX_TETES
    float2 tq = float2(s.x * rasio, s.y) * 14 / fx[8].z, ti = floor(tq);
    float tr = acak(ti); float tk = frac(waktu * 0.12 * fx[8].y + tr * 9);
    float2 td = frac(tq) - 0.5 - (float2(acak(ti + 5), acak(ti + 8)) - 0.5) * 0.5; td.y -= tk * 0.25;
    float tm = step(acak(ti + 2), fx[8].x * 0.6) * smoothstep(0.17, 0.1, length(td)) * smoothstep(1, 0.7, tk);
    uv -= td * tm * 0.12;
#endif
    float3 c = latar(uv, float2((uv.x - 0.5) * rasio, uv.y));
    float2 p = float2(s.x * rasio, s.y);
#ifdef FX_TETES
    c += tm * smoothstep(0.02, -0.1, td.y) * 0.18 * fxw[8].rgb;
#endif
#ifdef FX_AIR
    float ka = abs(derau(p * 9 / fx[5].z + waktu * 0.5 * fx[5].y) - derau(p * 9 / fx[5].z + 5 - waktu * 0.4 * fx[5].y));
    c += fxw[5].rgb * pow(saturate(1 - ka * 5), 3) * 0.25 * fx[5].x * (1 - s.y * 0.6);
#endif
#ifdef FX_CAHAYA
    float sd = atan2(s.x * rasio + 0.25, s.y + 0.35) * 14 * fx[6].z;
    float sh = derau(float2(sd, waktu * 0.25 * fx[6].y)) * derau(float2(sd * 2.3 + 4, waktu * 0.18 * fx[6].y));
    c += fxw[6].rgb * sh * fx[6].x * 1.1 * saturate(1.15 - length(s * float2(0.8, 1)));
#endif
#ifdef FX_KABUT
    float2 kp = p * 2.2 / fx[7].z + float2(waktu * 0.05 * fx[7].y, 0) + tetikus * 0.15;
    c = lerp(c, fxw[7].rgb, saturate(kabut(kp + kabut(kp + waktu * 0.03 * fx[7].y)) * fx[7].x * smoothstep(0.1, 1, s.y) * 1.2));
#endif
#ifdef FX_KILAP
    float kl = frac((s.x + s.y * 0.4) * 0.5 - waktu * 0.12 * fx[10].y);
    c += fxw[10].rgb * fx[10].x * 0.5 * smoothstep(0.06 * fx[10].z, 0, abs(kl - 0.5)) * (0.4 + dot(c, 0.33));
#endif
#ifdef FX_SALJU
    c = lerp(c, fxw[0].rgb, saturate(butir(p, float2(0.03, 0.12) * fx[0].y, fx[0].z, fx[0].x * 0.7, 0.8 * fx[0].y)));
#endif
#ifdef FX_HUJAN
    for (int hi = 0; hi < 3; hi++) {
        float2 hq = float2(p.x + p.y * 0.12, p.y) * float2(50 + hi * 30, 2.2 + hi) / fx[1].z;
        float hr = acak(float2(floor(hq.x), hi)); hq.y -= waktu * (4 + hr * 3) * fx[1].y + hr * 20;
        float ha = step(acak(floor(hq) + hi * 9), fx[1].x * 0.4) * smoothstep(0.5, 0.1, abs(frac(hq.x) - 0.5)) * smoothstep(0.6, 1, frac(hq.y)) * step(frac(hq.y), 0.98);
        c = lerp(c, fxw[1].rgb, ha * (0.4 - hi * 0.1));
    }
#endif
#ifdef FX_DEBU
    c += fxw[2].rgb * butir(p, float2(0.012, -0.015) * fx[2].y, fx[2].z * 0.45, fx[2].x * 0.5, 0.5 * fx[2].y) * 0.35;
#endif
#ifdef FX_KILAU
    float2 lq = p * 12 / fx[3].z, li = floor(lq), lf = frac(lq) - 0.5; float lr = acak(li);
    float lb = pow(saturate(sin(waktu * 1.5 * fx[3].y + lr * 60)), 12) * step(acak(li + 3), fx[3].x * 0.5);
    c += fxw[3].rgb * lb * (smoothstep(0.03, 0, abs(lf.x)) * smoothstep(0.35, 0, abs(lf.y)) + smoothstep(0.03, 0, abs(lf.y)) * smoothstep(0.35, 0, abs(lf.x)));
#endif
#ifdef FX_BATANG
    float bx = (s.x - 0.1) / 0.8 * 64;
    if (bx >= 0 && bx < 64) {
        float bh = pita((uint)bx) * 0.25 * fx[11].z;
        c = lerp(c, fxw[11].rgb, fx[11].x * step(abs(frac(bx) - 0.5), 0.35) * step(1 - bh - 0.002, s.y));
    }
#endif
    c *= rona.rgb;
#ifdef NADA
    c = (c + nada.x - 0.5) * nada.y + 0.5;
    float3 k = 0.57735; float hc = cos(nada.w), hs = sin(nada.w);
    c = c * hc + cross(k, c) * hs + k * dot(k, c) * (1 - hc);
    c = lerp(dot(c, float3(0.299, 0.587, 0.114)), c, nada.z);
    float3 g = lerp(dot(c, float3(0.299, 0.587, 0.114)), c, gain.a) * gain.rgb + lift.rgb;
    c = lerp(c, g, lift.a);
#endif
    float2 q = px - kotakTeks.xy;
    if (all(q >= 0) && all(q < kotakTeks.zw)) c = lerp(c, warnaTeks.rgb, teks.Load(int3(q, 0)));
    float n = frac(52.9829189 * frac(dot(pos.xy, float2(0.06711056, 0.00583715))));
    return float4(c + (n - 0.5) / 255.0, 1);
}
