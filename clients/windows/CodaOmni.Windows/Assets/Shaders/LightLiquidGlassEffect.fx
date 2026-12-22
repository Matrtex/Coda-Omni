// Windows Direct3D (ps_2_0) 全应用统一浅色模式 Apple Music Web 纯净霜雾磨砂着色器（通体均匀柔焦漫射 + 零顶面白边/零彩虹噪边）。

sampler2D Input : register(s0);

// c0: (widthPx, heightPx, halfW, halfH)
float4 Params0 : register(c0);
// c1: (invWidth, invHeight, innerHalfX, innerHalfY)
float4 Params1 : register(c1);
// c2: (refractPx, caPx, saturation, veilAlpha)
float4 Params2 : register(c2);
// c3: (shadowLift, edgeDarken, topGloss, lensMag)
float4 Params3 : register(c3);
// c4: (cornerRadius, invBevel, 0, 0)
float4 Params4 : register(c4);

float4 main(float2 uv : TEXCOORD) : COLOR
{
    // 1. 通用圆角矩形 / 胶囊 / 正圆精确 SDF（仅用于最外缘 1.5px 极轻轮廓收口，杜绝任何宽白边）
    float2 p = uv * Params0.xy - Params0.zw;
    float2 ap = abs(p);
    float2 q = ap - Params1.zw;
    float2 qPos = max(q, 0.0);
    float invLenPos = rsqrt(dot(qPos, qPos) + 0.0001);
    float lenPos = 1.0 / invLenPos;
    float d = lenPos + min(max(q.x, q.y), 0.0) - Params4.x;

    float2 flatN = (q.x > q.y) ? float2(1.0, 0.0) : float2(0.0, 1.0);
    float isCorner = step(0.001, max(q.x, q.y));
    float2 n = lerp(flatN, qPos * invLenPos, isCorner) * sign(p);

    float edge = saturate(1.0 + d * Params4.y);
    float edge2 = edge * edge;
    float edge4 = edge2 * edge2;
    float edge6 = edge4 * edge2;

    // 2. 纯净直采高半径磨砂底色（极微边缘收敛，零重影与色散）
    float2 baseUv = saturate(uv - n * (edge2 * Params2.x) * Params1.xy);
    float3 rgb = tex2D(Input, baseUv).rgb;

    // 3. Apple Music Web 均匀中性霜雾银白半透（通体一致、零顶面白边、暗封面上保持干净浅银灰）
    float luma = dot(rgb, float3(0.299, 0.587, 0.114));
    rgb = saturate(lerp(float3(luma, luma, luma), rgb, Params2.z));
    float veil = saturate(Params2.w + Params3.x * (1.0 - luma));
    float3 frostTint = float3(0.945, 0.948, 0.955);
    rgb = lerp(rgb, frostTint, veil);

    // 4. 仅保留最外缘 1~1.5px 极克制轮廓厚度（白底清晰独立，彻底零顶面白带）
    float rimDepth = edge6 * Params3.y;

    return float4(saturate(rgb - rimDepth), 1.0);
}
