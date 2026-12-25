// 将 WPF 玻璃折射和主题波纹移植到 D3D11，所有几何距离保持逻辑像素。
Texture2D scene : register(t0);
Texture2D frozen : register(t1);
SamplerState linearClamp : register(s0);

cbuffer Effect : register(b0) {
    float2 extent;
    float dipPerPixel;
    float light;
    float2 center;
    float2 halfSize;
    float radius;
    float fade;
    float2 padding;
    float4 phase;
};

float4 screen(uint vertex : SV_VertexID) : SV_Position {
    return float4(vertex == 1 ? 3 : -1, vertex == 2 ? -3 : 1, 0, 1);
}

// 根据背景亮度、主题和透镜尺寸调节颜色，倒角区域增加色散。
float3 blur(float2 uv) {
    const float coefficients[] = {0.0625, 0.25, 0.375, 0.25, 0.0625};
    float2 stepUV = (light ? 3.6 : 4.1) / extent;
    float3 rgb = 0;
    [unroll] for (int y = -2; y <= 2; ++y) {
        [unroll] for (int x = -2; x <= 2; ++x) {
            rgb += scene.SampleLevel(linearClamp, uv + float2(x, y) * stepUV, 0).rgb
                 * coefficients[x + 2] * coefficients[y + 2];
        }
    }
    return rgb;
}

float4 glass(float4 pixel : SV_Position) : SV_Target {
    float2 pos = pixel.xy * dipPerPixel;
    float2 p = pos - center;
    float2 h = halfSize - radius;
    float2 q = p - clamp(p, -h, h);
    float invLen = rsqrt(dot(q, q) + 0.0001);
    float edge = radius - dot(q, q) * invLen;
    float coverage = saturate(0.5 + edge / dipPerPixel);
    clip(coverage - 0.0001);

    float2 n = q * invLen;
    float scale = clamp(min(halfSize.x, halfSize.y) / 26, 0.45, 1.12);
    float inset = saturate(edge / max(4.5, 7.5 * scale));
    float slope = 1.0 - inset;
    float2 offset = n * (slope * slope * slope * scale) / extent;
    float2 uv = (pos - p * (0.018 * inset)) / extent - offset * 6.5;
    float3 rgb = blur(uv);
    if (edge < 8.5) {
        rgb.r = blur(uv - offset * 0.75).r;
        rgb.b = blur(uv + offset * 0.75).b;
    }

    float l = dot(rgb, float3(0.299, 0.587, 0.114));
    rgb = saturate(rgb + (rgb - l) * ((light ? 0.32 : 0.38) * saturate(l * 4.35 - 0.22)));
    float veil = light ? (0.18*l - 0.68)*l + 0.72 : (0.14*l + 0.14)*l + 0.18;
    float3 tint = light ? float3(0.968, 0.974, 0.986) : float3(0.05, 0.055, 0.07);
    rgb = lerp(rgb, tint, veil) + (light ? -0.05 * saturate(1 - edge * 0.714) : 0.02);

    float rim = saturate(1.0 - abs(edge - 0.75) * 1.54);
    float d = dot(n, float2(-0.741, -0.671));
    float mask = 0.12 + (d * d * d * d) * (d >= 0.0 ? 0.88 : 0.48);
    float3 glow = rgb * 0.798 + float3(0.535, 0.548, 0.571);
    rgb += glow * (rim * mask * (light ? 0.36 : 0.22));
    return float4(lerp(scene.Load(int3(pixel.xy, 0)).rgb, saturate(rgb), coverage * fade), 1);
}

float3 disperse(Texture2D image, float2 uv, float2 offset) {
    return float3(image.SampleLevel(linearClamp, uv + offset, 0).r,
                  image.SampleLevel(linearClamp, uv, 0).g,
                  image.SampleLevel(linearClamp, uv - offset, 0).b);
}

float4 wave(float4 pixel : SV_Position) : SV_Target {
    float2 p = pixel.xy * dipPerPixel;
    float2 raw = p - center;
    float dist = sqrt(dot(raw, raw) + 0.001);
    float2 dir = raw / dist;
    float c = dir.x, s = dir.y;
    float4 harmonics = float4(c*c - s*s, 2*c*s, c*(4*c*c-3), s*(3-4*s*s));
    float organic = dot(harmonics, phase);
    float d = dist - radius + organic;
    float u = d / 108.0;
    float lens = exp2(-u*u*2.55);
    float2 tang = float2(-s, c);
    float2 uv = (p + (-dir * (u*64.0*2.85) + tang * (organic*0.58)) * (lens*fade)) / extent;
    float2 offset = dir * (13.0 * fade * lens) / extent;
    float reveal = saturate(0.5 - d * 0.048);
    float3 rgb = lerp(disperse(frozen, uv, offset), disperse(scene, uv, offset), reveal);
    float crest = exp2(-u*u*42.0) * 0.72;
    float echo = exp2(-(u + 0.38)*(u + 0.38)*22.0);
    float3 tint = light ? float3(0.42, 0.80, 1) : float3(0.92, 0.42, 0.78);
    return float4(saturate(rgb + (tint * (lens*0.36 + echo*0.48) + crest) * fade), 1);
}
