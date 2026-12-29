// 迷你播放器展开与收起时的玻璃折射着色器。
package dev.codaomni.android.ui.components

/** OriginOS 7 / iOS 26 温润液态玻璃实时折射着色器：克制液腰表面张力、柔和弯月面微弧与单向掠过焦散光波。 */
internal const val MINI_PLAYER_CAPSULE_AGSL = """
$LIGHT_GLASS_AGSL
uniform shader uInput;
uniform float2 uSize;
uniform float2 uPillCenter;
uniform float2 uPillHalf;
uniform float uPillR;
uniform float uExpand;
uniform float uTension;
uniform float uFlowDir;
uniform float uIsLight;
uniform float uTintAlpha;
uniform float uSaturation;
uniform float uPxPerDp;
uniform float uBevelPx;
uniform float uRefractPx;
uniform float uDispersionPx;
uniform float uPressGlow;
uniform float4 uDockCanvas;

float dropletSdf(float2 p, float2 b, float r) {
    float halfW = max(b.x, 1.0);
    float normX = clamp((p.x + halfW) / (2.0 * halfW), 0.0, 1.0);
    float absT = clamp(abs(uTension), 0.0, 0.35);
    float motion = smoothstep(0.001, 0.16, absT);

    // 1. 克制温润的泊松液腰微收（3.8dp 优雅弧度，既有水感又绝不变形为夸张哑铃）
    float bell = sin(normX * 3.1415926);
    float waistPinch = (bell * bell) * absT * 10.5 * uPxPerDp * smoothstep(0.10, 0.48, uExpand);

    // 2. 前端圆润、尾端微倾的自然弯月面张力弧
    float flowBias = clamp(uTension * 2.2, -1.0, 1.0);
    float meniscus = flowBias * (0.5 - normX) * 1.45 * uPxPerDp * motion;

    float localHalfH = clamp(b.y - waistPinch + meniscus, b.y * 0.84, b.y + 1.4 * uPxPerDp);
    float localR = min(r, localHalfH);
    float2 q = abs(p) - max(float2(b.x, localHalfH) - float2(localR), float2(0.0));
    return length(max(q, float2(0.0))) + min(max(q.x, q.y), 0.0) - localR;
}

half4 main(float2 fragCoord) {
    float2 localP = fragCoord - uPillCenter;
    float d = dropletSdf(localP, uPillHalf, uPillR);
    float bodyAlpha = smoothstep(1.05, -0.95, d);
    if (bodyAlpha <= 0.002) {
        return half4(0.0);
    }

    float eps = 1.05;
    float gx = dropletSdf(localP + float2(eps, 0.0), uPillHalf, uPillR) - dropletSdf(localP - float2(eps, 0.0), uPillHalf, uPillR);
    float gy = dropletSdf(localP + float2(0.0, eps), uPillHalf, uPillR) - dropletSdf(localP - float2(0.0, eps), uPillHalf, uPillR);
    float2 g = float2(gx, gy);
    float gLen = length(g);
    float2 n = (gLen > 0.0001) ? (g / gLen) : float2(0.0, -1.0);

    float motionWave = smoothstep(0.001, 0.18, abs(uTension));
    float edgeDistPx = max(-d, 0.0);
    float inset = clamp(edgeDistPx / max(uBevelPx, 1.0), 0.0, 1.0);
    float bevelSlope = pow(1.0 - inset, 2.5);
    float dynRefract = uRefractPx + 3.2 * uPxPerDp * motionWave;
    float dynDisp = uDispersionPx + 0.85 * uPxPerDp * motionWave;
    float2 samplePos = fragCoord - n * (bevelSlope * dynRefract);
    float2 disp = n * (bevelSlope * dynDisp);
    float2 maxC = max(uSize - float2(1.0), float2(0.0));

    float rCh = uInput.eval(clamp(samplePos - disp, float2(0.0), maxC)).r;
    float gCh = uInput.eval(clamp(samplePos,        float2(0.0), maxC)).g;
    float bCh = uInput.eval(clamp(samplePos + disp, float2(0.0), maxC)).b;
    float3 rgb = float3(rCh, gCh, bCh);

    // 按折射后的屏幕位置收尽封面色，保留完整倒角和高光。其他玻璃控件不参与底栏过渡。
    if (uDockCanvas.a > 0.0) {
        float y = localP.y / max(uPillHalf.y, 1.0);
        rgb = mix(rgb, uDockCanvas.rgb, smoothstep(-1.0, 0.0, y));
        // 下半部透出同坐标的银盐底纹，沿玻璃轮廓保留原有不透明度。
        bodyAlpha *= 1.0 - 0.75 * smoothstep(-0.10, 0.24, y) * smoothstep(0.0, uBevelPx, edgeDistPx);
    }

    float luma = dot(rgb, float3(0.299, 0.587, 0.114));
    float satBoost = mix(1.0, uSaturation, smoothstep(0.05, 0.28, luma));
    rgb = clamp(mix(float3(luma), rgb, satBoost), 0.0, 1.0);

    if (uIsLight > 0.5) {
        rgb = lightGlass(rgb, luma, uTintAlpha, edgeDistPx / uPxPerDp);
    } else {
        float adaptiveShade = clamp(0.68 + uTintAlpha * 0.50 + 0.08 * smoothstep(0.32, 0.88, luma), 0.84, 0.94);
        rgb = mix(rgb, float3(0.062, 0.068, 0.086), adaptiveShade);
        rgb += float3(0.024, 0.028, 0.038) * (1.0 - bevelSlope * 0.5);
    }

    float crispRim = smoothstep(1.35 * uPxPerDp, 0.45 * uPxPerDp, edgeDistPx) * smoothstep(0.0, 0.35 * uPxPerDp, edgeDistPx);
    float2 lightDir = normalize(float2(-0.74, -0.67));
    float specularMask = 0.16 + pow(max(dot(n, lightDir), 0.0), 3.4) * 0.52 + pow(max(dot(n, -lightDir), 0.0), 4.0) * 0.22;
    float3 envLight = mix(float3(0.92, 0.95, 1.0), clamp(rgb * 1.30 + 0.18, 0.0, 1.0), 0.45);
    float rimPower = (uIsLight > 0.5 ? 0.36 : 0.22) + 0.10 * motionWave;
    rgb += envLight * (crispRim * specularMask * rimPower);

    float normX = clamp((localP.x + max(uPillHalf.x, 1.0)) / max(2.0 * uPillHalf.x, 1.0), 0.0, 1.0);
    float waveFront = (uFlowDir >= 0.0) ? (1.0 - clamp(uExpand, 0.0, 1.0)) : clamp(uExpand, 0.0, 1.0);
    float causticBand = exp(-pow((normX - waveFront) * 4.0, 2.0)) * motionWave;
    float sheenSweep = (bevelSlope * 0.065 + causticBand * 0.11) * motionWave;
    float pressBoost = uPressGlow * (1.0 - bevelSlope * 0.5) * ((uIsLight > 0.5) ? 0.14 : 0.11);
    rgb = clamp(rgb + float3(sheenSweep + pressBoost), 0.0, 1.0);

    // 仅为浅色底栏的玻璃外沿补少量中性暗部。沿实际液滴轮廓衰减，保留内侧高光。
    if (uIsLight > 0.5 && uDockCanvas.a > 0.0) {
        float contact = 1.0 - smoothstep(0.10, 1.15, edgeDistPx / uPxPerDp);
        rgb *= 1.0 - 0.125 * contact;
    }
    return half4(half3(rgb * bodyAlpha), half(bodyAlpha));
}
"""
