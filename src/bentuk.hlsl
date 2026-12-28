// Bentuk dan bayangan dari gambar: R terang, G lapisan 1, B lapisan 2, A seberapa besar tiap piksel ikut bergerak.
// Warna lapisan dihitung relatif ke warna bawaan, jadi tanpa perubahan hasilnya sama dengan gambarnya.
float3 dasar(float a, float b, float y) { return lerp(a, b, y) / 255; }
float3 latar(float2 uv, float2 p) {
    float r = (sumber.x / sumber.y) / (res.x / res.y);
    if (r > 1) uv.x = (uv.x - 0.5) / r + 0.5; else uv.y = (uv.y - 0.5) * r + 0.5;
    const float2 arah = float2(-0.80729, 0.59014);
    float4 g = gambar.SampleLevel(samp, uv, 0);
    uv += sin(t + gelombang.y * dot(uv, arah)) * float2(arah.y, -arah.x) * gelombang.x * g.a;
    g = gambar.SampleLevel(samp, uv, 0);
    float y1 = saturate(uv.y / 0.6);
    float3 rona1 = lerp(warna[0].rgb, warna[1].rgb, y1) / dasar(62, 28, y1);
    float3 rona2 = lerp(warna[2].rgb, warna[3].rgb, uv.y) / dasar(34, 23, uv.y);
    float3 rona3 = lerp(warna[4].rgb, warna[5].rgb, uv.y) / dasar(47, 24, uv.y);
    return g.r * (rona1 * g.g + rona2 * g.b + rona3 * saturate(1 - g.g - g.b));
}
