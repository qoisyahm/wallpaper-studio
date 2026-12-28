// Menggambar wallpaper lama di atas yang baru; alpha = seberapa banyak yang lama masih terlihat.
cbuffer T : register(b0) { float k; float jenis; float2 res; };
Texture2D lama : register(t0);
SamplerState samp : register(s0);
float acak(float2 p) { p = frac(p * float2(123.34, 456.21)); p += dot(p, p + 45.32); return frac(p.x * p.y); }
float derau(float2 p) {
    float2 i = floor(p), f = frac(p); f = f * f * (3 - 2 * f);
    return lerp(lerp(acak(i), acak(i + float2(1, 0)), f.x), lerp(acak(i + float2(0, 1)), acak(i + 1), f.x), f.y);
}
float ambang(float v, float halus) { return smoothstep(0, halus, v - k * (1 + halus) + halus); }
float4 ps(float4 pos : SV_Position) : SV_Target {
    float2 uv = pos.xy / res, c = uv - 0.5; float r = res.x / res.y; float2 q = float2(c.x * r, c.y);
    float a = 1; float2 o = uv; float3 tambah = 0; float gelap = 1;
    [branch] switch ((int)jenis) {
    case 1: a = 1 - k; break;                                                             // memudar
    case 2: a = step(k, acak(floor(float2(uv.x * r, uv.y) * 12)) * 0.99); break;          // mozaik
    case 3: a = step(k, acak(pos.xy * 0.37) * 0.99); break;                               // larut
    case 4: o.x += k; a = step(o.x, 1); break;                                            // geser datar
    case 5: o.y += k; a = step(o.y, 1); break;                                            // geser tegak
    case 6: a = ambang(uv.x, 0.3); break;                                                 // usap datar
    case 7: a = ambang(uv.y, 0.3); break;                                                 // usap tegak
    case 8: a = ambang(derau(q * 4) * 0.6 + derau(q * 9) * 0.4, 0.25); break;             // awan
    case 9: { float v = derau(q * 5) * 0.7 + derau(q * 21) * 0.3; a = ambang(v, 0.02);    // kertas terbakar
        float e = smoothstep(0.12, 0, v - k * 1.02); gelap = 1 - e; tambah = float3(1, 0.4, 0.05) * e * smoothstep(0, 0.4, e) * (1 - k); break; }
    case 10: a = 1 - smoothstep(-0.01, 0.01, k * length(float2(r, 1)) * 0.51 - length(q)); break;       // lingkaran
    case 11: { float s = sign(frac(uv.x * 10) - 0.5); o.y += s * k; a = step(abs(o.y - 0.5), 0.5); break; } // resleting
    case 12: o.x += (uv.x < 0.5 ? 1 : -1) * k * 0.5; a = step(k * 0.5, abs(c.x)); break;  // pintu
    case 13: a = step(k, frac(uv.y * 14)); break;                                         // garis
    case 14: o = c * (1 - k * 0.6) + 0.5; a = 1 - k; break;                               // zoom
    case 15: o.y -= k * (0.6 + derau(float2(uv.x * 30, 3)) * 1.6); a = step(0, o.y); break;             // meleleh
    case 16: { float n = lerp(200, 8, sin(k * 3.14159 * 0.5)); o = (floor(uv * float2(n * r, n)) + 0.5) / float2(n * r, n); a = 1 - smoothstep(0.5, 1, k); break; } // piksel
    case 17: { float y = floor(uv.y * 12); a = step(k, acak(float2(floor(uv.x * 12 + 0.5 * fmod(y, 2)), y)) * 0.5 + (1 - uv.y) * 0.49); break; } // bata
    case 18: gelap = saturate(1 - k * 2); a = k < 0.5 ? 1 : 1 - (k - 0.5) * 2; break;     // lewat hitam
    case 19: a = ambang(atan2(q.x, -q.y) / 6.28318 + 0.5, 0.03); break;                   // jarum jam
    case 20: { float s = k * 6 * (1 - saturate(length(q))); o = float2((q.x * cos(s) - q.y * sin(s)) / r, q.x * sin(s) + q.y * cos(s)) + 0.5; a = 1 - k; break; } // pusaran
    case 21: { float y = max(1 - k * 1.6, 0.004), x = 1 - saturate(k * 2.5 - 1.5); o = c / float2(max(x, 0.001), y) + 0.5;
        a = step(max(abs(o.x - 0.5), abs(o.y - 0.5)), 0.5); tambah = k * 0.6; break; }    // TV tabung mati
    case 22: { float l = length(q); float s = 1 / max(1 - k, 0.001); o = c * lerp(1, s, saturate(1 - l) ) + 0.5; a = 1 - smoothstep(0, 0.1, k * 1.3 - (1.1 - l)); break; } // lubang hitam
    case 23: { float2 g = floor(q * 7 + derau(q * 3) * 2); float s = acak(g); float m = saturate(k * 2 - s); o = uv - float2((s - 0.5) * 0.4, m * 1.2) * m; a = 1 - smoothstep(0.7, 1, m); break; } // kaca pecah
    case 24: a = ambang(derau(float2(uv.x * 3 + derau(q * 14) * 0.4, floor(uv.y * 9) * 7.3)) * 0.5 + uv.x * 0.5, 0.04); break;  // sapuan kuas
    case 25: { float v = saturate(length(c) * 1.3) * 0.7 + derau(q * 16) * 0.3; a = ambang(1 - v, 0.15); tambah = float3(0.3, 0.45, 0.6) * a * (1 - a) * 2; break; } // es
    default: a = 0; break;
    }
    return float4(lama.SampleLevel(samp, o, 0).rgb * gelap + tambah, a);
}
