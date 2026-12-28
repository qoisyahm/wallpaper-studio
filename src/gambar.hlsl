float3 latar(float2 uv, float2 p) {
    float a = gelombang.x * 0.35;
    if (a > 0) {
        uv = 0.5 + (uv - 0.5) * (1 - 4 * a);
        uv += a * float2(sin(gelombang.y * p.y * 2 + t), sin(gelombang.y * p.x * 2 - 0.7 * t));
    }
    float r = (sumber.x / sumber.y) / (res.x / res.y);
    if (sumber.z == 0) { if (r > 1) uv.x = (uv.x - 0.5) / r + 0.5; else uv.y = (uv.y - 0.5) * r + 0.5; }
    else if (sumber.z == 1) { if (r > 1) uv.y = (uv.y - 0.5) * r + 0.5; else uv.x = (uv.x - 0.5) / r + 0.5; }
    else if (sumber.z == 3) uv = (uv - 0.5) * res / sumber.xy + 0.5;
    if (sumber.z != 0 && any(abs(uv - 0.5) > 0.5)) return 0;
    return gambar.SampleLevel(samp, uv, 0).rgb;
}
