// Windows Direct3D (ps_2_0) 全应用统一浅色模式 iOS/iPadOS 26 物理双区液态玻璃透镜着色器：
// 支持任意圆角矩形、胶囊与正圆（悬浮播放胶囊、卡片播放钮、居中轻提示、播放列表抽屉、音质浮层共享同一套光学折射参数）。

sampler2D Input : register(s0);

// c0: (widthPx, heightPx, halfW, halfH)
float4 Params0 : register(c0);
// c1: (invWidth, invHeight, innerHalfX, innerHalfY)
float4 Params1 : register(c1);
// c2: (refractPx, caPx, centerSat, edgeSatBoost)
float4 Params2 : register(c2);
// c3: (centerVeil, edgeVeilDrop, rimGloss, invBevel)
float4 Params3 : register(c3);
// c4: (cornerRadius, lensMag, darkLiftGain, 0)
float4 Params4 : register(c4);

float4 main(float2 uv : TEXCOORD) : COLOR
{
    // 1. 通用圆角矩形 / 胶囊 / 正圆精确 SDF 与平滑单位外法线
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

    // edge: 0（平坦晶透中心） -> 1（外缘弯曲玻璃折射棱面）
    float edge = saturate(1.0 + d * Params3.w);
    float edge2 = edge * edge;
    float edge3 = edge2 * edge;
    float edge4 = edge2 * edge2;

    // 2. 斯涅尔凸透镜边缘弯折折射 + 细微光学色散
    float2 baseUv = uv - n * (edge3 * Params2.x) * Params1.xy - (uv - 0.5) * Params4.y;
    float2 ca = n * (edge4 * Params2.y) * Params1.xy;

    float3 rgb;
    rgb.r = tex2D(Input, saturate(baseUv - ca)).r;
    rgb.g = tex2D(Input, saturate(baseUv)).g;
    rgb.b = tex2D(Input, saturate(baseUv + ca)).b;

    // 3. iOS 26 双区光学分频：中心高明度清透白晶（深暗封面自动抬亮），边缘低白雾高饱和流光折射
    float luma = dot(rgb, float3(0.299, 0.587, 0.114));
    float sat = Params2.z + edge2 * Params2.w;
    rgb = saturate(lerp(float3(luma, luma, luma), rgb, sat));

    float darkLift = (1.0 - luma) * Params4.z * (1.0 - edge2);
    float veil = saturate(Params3.x - edge2 * Params3.y + darkLift);
    rgb = lerp(rgb, float3(1.0, 1.0, 1.0), veil);

    // 4. iOS 26 菲涅尔曲壁晶光高光（顶沿主天光 + 全周柔亮棱，彻底零黑边）
    float fresnelRim = edge4 * Params3.z * (0.58 + 0.42 * saturate(-n.y * 0.75 + 0.35));

    return float4(saturate(rgb + fresnelRim), 1.0);
}
