// Windows Direct3D (ps_2_0) 全应用统一 OriginOS 7 / iOS 26 物理液态玻璃着色器：
// 100% 兼容硬件 GPU 与软件/RenderTargetBitmap 渲染；深浅双模式统一运行 C1 连续圆角倒角折射、RGB 微色散、动态透彩、单调二次曲线自适应护字、1px 45° 边缘光与悬停弥散光。

sampler2D Input : register(s0);

// c0: (width, height, halfW, halfH)
float4 Params0 : register(c0);
// c1: (invWidth, invHeight, innerHalfX, innerHalfY)
float4 Params1 : register(c1);
// c2: (refractPx, dispersionPx, satDelta, veilA)
float4 Params2 : register(c2);
// c3: (veilB, veilC, edgeDarken, liftBias)
float4 Params3 : register(c3);
// c4: (tintR, tintG, tintB, rimPower)
float4 Params4 : register(c4);
// c5: (cornerRadius, invBevelPx, pressGlowEffective, 0)
float4 Params5 : register(c5);

float4 main(float2 uv : TEXCOORD0) : COLOR0
{
    float2 normP = uv * 2.0 - 1.0;
    float2 p = normP * Params0.zw;

    // 精确解析 C1 连续圆角外缘有符号向量与法线（p - clamp(p, -innerHalf, innerHalf) 零分支、零折痕）
    float2 qSigned = p - clamp(p, -Params1.zw, Params1.zw);
    float qLenSq = dot(qSigned, qSigned);
    float invQLen = rsqrt(qLenSq + 0.0001);
    float edgeDist = Params5.x - qLenSq * invQLen;
    float2 n = qSigned * invQLen;

    // 7.5px 紧凑玻璃倒角折射 + 0.75px RGB 微色散（中腹 80% 文字区保持清晰无畸变）
    float inset = saturate(edgeDist * Params5.y);
    float om = 1.0 - inset;
    float bevelSlope = om * om * om;

    float2 nUv = n * (bevelSlope * Params1.xy);
    float2 baseUv = uv - nUv * Params2.x - normP * (0.009 * inset);
    float2 dispUv = nUv * Params2.y;

    float rCh = tex2D(Input, baseUv - dispUv).r;
    float gCh = tex2D(Input, baseUv).g;
    float bCh = tex2D(Input, baseUv + dispUv).b;
    float3 rgb = float3(rCh, gCh, bCh);

    // OriginOS 7 动态透彩增艳（浅 1.32x / 深 1.38x，暗部平滑回落防噪点）
    float luma = dot(rgb, float3(0.299, 0.587, 0.114));
    rgb = saturate(rgb + (rgb - luma) * (Params2.z * saturate(luma * 4.35 - 0.22)));

    // 深浅统一单调二次曲线自适应护字（浅色黑封面托亮至 0.72，深色亮封面压暗至 0.46，零分支零截断）
    float veil = saturate((Params3.y * luma + Params3.x) * luma + Params2.w);
    rgb = lerp(rgb, Params4.xyz, veil) + Params3.w - saturate(1.0 - edgeDist * 0.714) * Params3.z;

    // 物理级 1px（0.10–1.40px）纤锐 45° 斜角边缘光，按折射背景色染色，彻底消除 360° 死板白边
    float crispRim = saturate(1.0 - abs(edgeDist - 0.75) * 1.54);
    float dotL = dot(n, float2(-0.741, -0.671));
    float d2 = dotL * dotL;
    float specMask = 0.12 + (d2 * d2) * ((dotL >= 0.0) ? 0.88 : 0.48);
    float3 envLight = rgb * 0.798 + float3(0.535, 0.548, 0.571);
    rgb += envLight * (crispRim * specMask * Params4.w);

    // 悬停 / 点触中心径向弥散光（pressGlow）
    rgb = saturate(rgb + saturate(1.0 - dot(normP, normP)) * Params5.z);

    return float4(rgb, 1.0);
}
