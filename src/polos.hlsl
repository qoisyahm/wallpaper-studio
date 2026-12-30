float3 latar(float2 uv, float2 p) { return lerp(warna[4].rgb, warna[5].rgb, saturate(uv.y)); }
