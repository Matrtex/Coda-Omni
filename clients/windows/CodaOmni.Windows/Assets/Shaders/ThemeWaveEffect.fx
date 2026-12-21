// Windows Direct3D (ps_2_0) 全环境兼容硬件/合成液态玻璃主题波纹着色器：切比雪夫不规则液态波前 + 重度玻璃折射与虹彩色散。

sampler2D NewTex : register(s0);
sampler2D OldTex : register(s1);

// c0: (widthPx, heightPx, originXPx, originYPx)
float4 Params0 : register(c0);
// c1: (invWidth, invHeight, radiusPx, fade)
float4 Params1 : register(c1);
// c2: (invLensW, bendStrengthPx * fade, aberrationPx * fade, swirlScale * fade)
float4 Params2 : register(c2);
// c3: (0.56*swell*cos2t, 0.56*swell*sin2t, 0.44*swell*cos3t, 0.44*swell*sin3t)
float4 Params3 : register(c3);
// c4: (tintR, tintG, tintB, active)
float4 Params4 : register(c4);

float4 main(float2 uv : TEXCOORD) : COLOR
{
    float2 raw = uv * Params0.xy - Params0.zw;
    float invDist = rsqrt(dot(raw, raw) + 0.001);
    float dist = 1.0 / invDist;
    float2 dir = raw * invDist;
    float2 tang = float2(-dir.y, dir.x);

    // 2 阶 + 3 阶互质切比雪夫方向谐波：形成 5 瓣不规则流动液态水波前沿
    float c = dir.x;
    float s = dir.y;
    float cc = c * c;
    float ss = s * s;
    float2 h2v = float2(cc - ss, 2.0 * c * s);
    float2 h3v = float2(c * (4.0 * cc - 3.0), s * (3.0 - 4.0 * ss));
    float organicPx = dot(h2v, Params3.xy) + dot(h3v, Params3.zw);

    // d > 0 在波前之外（旧主题），d < 0 在波前之内（新主题）
    float d = dist - Params1.z + organicPx;
    float u = d * Params2.x;
    float uu = u * u;

    // 重度液态玻璃厚透镜折射 + 沿不规则波面的切向液态扭曲
    float env = exp2(-uu * 2.55);
    float slope = -u * env;
    float2 refractUv = (dir * (slope * Params2.y) + tang * (organicPx * env * Params2.w)) * Params1.xy;
    float2 baseUv = uv + refractUv;
    float2 caUv = dir * (Params2.z * env) * Params1.xy;

    float2 uvR = saturate(baseUv + caUv);
    float2 uvG = saturate(baseUv);
    float2 uvB = saturate(baseUv - caUv);

    float3 oldRgb = float3(tex2D(OldTex, uvR).r, tex2D(OldTex, uvG).g, tex2D(OldTex, uvB).b);
    float3 newRgb = float3(tex2D(NewTex, uvR).r, tex2D(NewTex, uvG).g, tex2D(NewTex, uvB).b);

    // 严格沿不规则液态波前边界切换颜色，未抵达区域 reveal 恒为 0
    float reveal = saturate(0.5 - d * 0.048) * Params4.w;
    float3 sceneRgb = lerp(oldRgb, newRgb, reveal);

    // 液态玻璃表面弯月高光、双层折射回响与虹彩光晕（Params4.xyz 已乘入 fade）
    float crest = exp2(-uu * 42.0) * Params1.w;
    float uEcho = u + 0.38;
    float echo = exp2(-uEcho * uEcho * 22.0);

    float3 outRgb = sceneRgb + Params4.xyz * (env * 0.36 + echo * 0.48) + crest;
    return float4(saturate(outRgb), 1.0);
}
