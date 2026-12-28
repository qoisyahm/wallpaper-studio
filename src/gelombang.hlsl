float jarak(float4 k, float2 p, float fase) {
    float th = tanh(k.z * (p.x - k.w));
    float riak = gelombang.x * (sin(gelombang.y * p.x + t + fase) + 0.6 * sin(gelombang.y * 1.7 * p.x - 0.7 * t + 2 * fase));
    float m = k.y * k.z * (1 - th * th);
    return (p.y - (k.x - k.y * th + riak)) / sqrt(1 + m * m);
}
float3 latar(float2 uv, float2 p) {
    float3 c = lerp(warna[4].rgb, warna[5].rgb, uv.y);
    float d = jarak(lengkung[1], p, 1.7);
    c *= 1 - gelombang.w * exp(-max(d, 0) / 0.05);
    c = lerp(c, lerp(warna[2].rgb, warna[3].rgb, uv.y), saturate(0.5 - d * res.y));
    d = jarak(lengkung[0], p, 0);
    if (d > 0) c *= 1 - gelombang.w * exp(-d / 0.05);
    return lerp(c, lerp(warna[0].rgb, warna[1].rgb, saturate(uv.y / 0.6)), saturate(0.5 - d * res.y));
}
