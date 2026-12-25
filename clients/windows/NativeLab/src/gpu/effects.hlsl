// 先在独立局部纹理分离模糊背景和阴影，再合成连续曲率、共享折射着色器及表面微粒。
Texture2D scene : register(t0);
Texture2D auxiliary : register(t1);
Texture2D grain : register(t2);
SamplerState linearClamp : register(s0);

cbuffer Effect : register(b0) {
    float2 extent;
    float dipPerPixel;
    float light;
    float2 center;
    float2 halfSize;
    float radius;
    float fade;
    float2 backdropOrigin;
    float4 phase;
    float4 orbRect;
    float4 orbMeta;
};

cbuffer Optics : register(b1) {
    float4 Params0;
    float4 Params1;
    float4 Params2;
    float4 Params3;
    float4 Params4;
    float4 Params5;
    float4 shadow;
    float4 finish;
    float2 origin;
    float2 inverseTexture;
    float2 span;
    uint colorPairs;
    uint shadowPairs;
    float2 blurScale;
    float2 blurSpan;
    float4 palette[13];
    float4 weights[132];
};

float4 screen(uint vertex : SV_VertexID) : SV_Position {
    return float4(vertex == 1 ? 3 : -1, vertex == 2 ? -3 : 1, 0, 1);
}

// 同 IosSquircleGeometry 的每角三段三次贝塞尔。利用对称性只求半个角，沿 45° 单调轴反解参数。
float corner(float ext, float r, float far, float near) {
    float k = saturate((ext / r - 1) / 0.6);
    float2 c = float2(lerp(0.82446334, 1.20766075, k), 0);
    float2 b = lerp(float2(0.65201921, 0.04620626), float2(0.88344781, 0), k);
    float2 a = lerp(float2(0.5, 0.1339746), float2(0.618, 0.094), k);
    float2 m = lerp(float2(0.34798079, 0.22174293), float2(0.35747747, 0.18625587), k);
    float2 localPos = float2(far, near) / r;
    float delta = localPos.x - localPos.y;
    bool middle = delta < a.x - a.y;
    float2 v0 = middle ? a : float2(ext / r, 0);
    float2 v1 = middle ? m : c;
    float2 v2 = middle ? m.yx : b;
    float2 v3 = middle ? a.yx : a;
    float2 x1 = 3 * (v1 - v0);
    float2 x2 = 3 * (v2 - 2*v1 + v0);
    float2 x3 = v3 - 3*v2 + 3*v1 - v0;
    float t = saturate((v0.x-v0.y-delta)/(v0.x-v0.y-v3.x+v3.y));
    [unroll] for (int i = 0; i < 3; i++) {
        float2 gap = ((x3*t+x2)*t+x1)*t+v0-localPos;
        float2 deriv = (3*x3*t+2*x2)*t+x1;
        t = saturate(t-(gap.x-gap.y)/(deriv.x-deriv.y));
    }
    float2 tangent = (3*x3*t+2*x2)*t+x1;
    float2 actual = ((x3*t+x2)*t+x1)*t+v0;
    return dot(localPos - actual, normalize(float2(tangent.y, -tangent.x))) * r;
}

float contour(float2 p, float2 halfDim, float r) {
    float2 d = halfDim - abs(p);
    float near = min(d.x, d.y);
    float far = max(d.x, d.y);
    float halfMin = min(halfDim.x, halfDim.y);
    r = min(r, halfMin);
    float ext = min(r * 1.6, halfMin);
    float dist = near;
    [branch] if (r > 0.05 && far - near < ext) {
        [branch] if (ext <= r + 0.001) {
            float2 q = max(r - d, 0);
            dist = r - length(q);
        } else {
            dist = corner(ext, r, far, near);
        }
    }
    return dist;
}

float cover(float dist) {
    return saturate(0.5 + dist / dipPerPixel);
}

float smax(float a, float b, float k) {
    float m = max(a, b);
    [branch] if (k > 0.001) {
        float h = max(k - abs(a - b), 0.0) / k;
        m += h * h * k * 0.25;
    }
    return m;
}

float dropletSdf(float2 posDip) {
    float dPanel = contour(posDip - center, halfSize, radius);
    float dOrb = contour(posDip - orbRect.xy, orbRect.zw, orbMeta.x);
    return smax(dPanel, dOrb, orbMeta.y);
}

float dropletPlateAlpha(float2 posDip) {
    float dPanel = contour(posDip - center, max(halfSize - 1.2, 0.5), max(0.0, radius - 0.5));
    float dOrb = contour(posDip - orbRect.xy, max(orbRect.zw - 1.2, 0.5), max(0.0, orbMeta.x - 0.5));
    return shadow.w * cover(smax(dPanel, dOrb, orbMeta.y));
}

float plateAlpha(float2 p) {
    float2 halfPlate = halfSize - 1.2;
    float alpha = shadow.w;
    if (finish.x == 2.0) {
        float x = saturate(0.5 + p.x / max(1.0, 2 * halfPlate.x));
        float a = floor(alpha * 255 * 0.58) / 255;
        float b = floor(alpha * 255 * 0.26) / 255;
        alpha = lerp(lerp(a, b, saturate(x / 0.38)), 0, saturate((x-0.38)/0.34));
    }
    return alpha * cover(contour(p, halfPlate, max(0, radius - 0.5)));
}

// 只输入已经画好的背景，阴影和文字不会进入折射采样；半分辨率模式下做 2x2 盒滤下采样。
float4 prepare(float4 pixel : SV_Position) : SV_Target {
    bool isDroplet = orbMeta.z > 0.5;
    bool needShadow = isDroplet || shadowPairs > 0;
    if (blurScale.x < 0.75) {
        float2 base = origin + floor(pixel.xy) * 2.0;
        float2 maxPos = origin + span - 1.0;
        float3 rgb = 0;
        float alpha = 0;
        [unroll] for (int dy = 0; dy < 2; dy++) {
            [unroll] for (int dx = 0; dx < 2; dx++) {
                float2 pos = min(base + float2(dx, dy), maxPos);
                rgb += scene.Load(int3(pos - backdropOrigin, 0)).rgb;
                if (needShadow) {
                    float2 posDip = (pos + 0.5) * dipPerPixel;
                    alpha += isDroplet ? dropletPlateAlpha(posDip) : plateAlpha(posDip - center);
                }
            }
        }
        return float4(rgb * 0.25, alpha * 0.25);
    }
    float2 pos = pixel.xy + origin;
    float2 posDip = pos * dipPerPixel;
    float3 rgb = scene.Load(int3(pos - backdropOrigin, 0)).rgb;
    float alpha = needShadow ? (isDroplet ? dropletPlateAlpha(posDip) : plateAlpha(posDip - center)) : 0.0;
    return float4(rgb, alpha);
}

float2 textureUV(float2 pixel) {
    return clamp(pixel, 0.5, blurSpan - 0.5) * inverseTexture;
}

float erfApprox(float x) {
    float s = sign(x);
    float a = abs(x);
    float t = 1.0 / (1.0 + 0.3275911 * a);
    float y = 1.0 - (((((1.061405429 * t - 1.453152027) * t) + 1.421413741) * t - 0.284496736) * t + 0.254829592) * t * exp(-a * a);
    return s * y;
}

float analyticShadow(float2 p) {
    float2 ps = p - float2(0.0, floor(shadow.y / dipPerPixel) * dipPerPixel);
    float2 halfPlate = halfSize - 1.2;
    float alpha = shadow.w;
    if (finish.x == 2.0) {
        float x = saturate(0.5 + ps.x / max(1.0, 2.0 * halfPlate.x));
        float a = floor(alpha * 255.0 * 0.58) / 255.0;
        float b = floor(alpha * 255.0 * 0.26) / 255.0;
        alpha = lerp(lerp(a, b, saturate(x / 0.38)), 0.0, saturate((x - 0.38) / 0.34));
    }
    float d = contour(ps, halfPlate, max(0.0, radius - 0.5));
    float sigma = max(shadow.x / 3.0, dipPerPixel * 0.5);
    return alpha * 0.5 * (1.0 + erfApprox(d / (1.41421356 * sigma)));
}

float4 gaussian(float2 localPos, float2 direction) {
    float3 rgb = 0;
    float alpha = 0;
    [loop] for (uint i = 0; i < colorPairs; i++) {
        float2 uv = textureUV(localPos + weights[i].x * direction);
        rgb += auxiliary.SampleLevel(linearClamp, uv, 0).rgb * weights[i].y;
    }
    [loop] for (uint j = 0; j < shadowPairs; j++) {
        float2 uv = textureUV(localPos + weights[j].z * direction);
        alpha += auxiliary.SampleLevel(linearClamp, uv, 0).a * weights[j].w;
    }
    return float4(rgb, alpha);
}

float4 horizontal(float4 pixel : SV_Position) : SV_Target {
    return gaussian(pixel.xy, float2(1, 0));
}

float4 vertical(float4 pixel : SV_Position) : SV_Target {
    return gaussian(pixel.xy, float2(0, 1));
}

float4 frosted(float2 uv) {
    float2 pos = center + (saturate(uv) - 0.5) * Params0.xy;
    // 原版 ShaderEffect 对已磨砂的图层按像素取样，二次线性过滤会推移高反差封面的边界。
    // 半像素边界向透镜中心取邻，避免浮点舍入在同一条边上交替选中两侧像素。
    float2 tie = sign(0.5 - uv) * 0.0001;
    float2 local = floor(pos / dipPerPixel + 0.5 + tie - phase.xy) + phase.xy;
    return auxiliary.SampleLevel(linearClamp, textureUV((local + 0.5 - origin) * blurScale), 0);
}

float4 frostedDip(float2 posDip) {
    float2 local = floor(posDip / dipPerPixel + 0.5 - phase.xy) + phase.xy;
    return auxiliary.SampleLevel(linearClamp, textureUV((local + 0.5 - origin) * blurScale), 0);
}

// 复用与 LightLiquidGlassEffect.fx 一致的深浅双模式液态玻璃光学公式，用于黏性合体水珠折射。
float3 refractDroplet(float2 posDip, float edgeDist) {
    float eps = 0.5;
    float dx = dropletSdf(posDip + float2(eps, 0.0)) - dropletSdf(posDip - float2(eps, 0.0));
    float dy = dropletSdf(posDip + float2(0.0, eps)) - dropletSdf(posDip - float2(0.0, eps));
    float2 grad = float2(dx, dy);
    float invLen = rsqrt(dot(grad, grad) + 0.0001);
    float2 n = -grad * invLen;

    float inset = saturate(edgeDist * Params5.y);
    float om = 1.0 - inset;
    float bevelSlope = om * om * om;

    float2 nDip = n * bevelSlope;
    float2 basePos = posDip - nDip * Params2.x;
    float2 dispDip = nDip * Params2.y;

    float3 rgb = float3(
        frostedDip(basePos - dispDip).r,
        frostedDip(basePos).g,
        frostedDip(basePos + dispDip).b
    );

    float luma = dot(rgb, float3(0.299, 0.587, 0.114));
    rgb = saturate(rgb + (rgb - luma) * (Params2.z * saturate(luma * 4.35 - 0.22)));

    float veil = saturate((Params3.y * luma + Params3.x) * luma + Params2.w);
    rgb = lerp(rgb, Params4.xyz, veil) + Params3.w - saturate(1.0 - edgeDist * 0.714) * Params3.z;

    float crispRim = saturate(1.0 - abs(edgeDist - 0.75) * 1.54);
    float dotL = dot(n, float2(-0.741, -0.671));
    float d2 = dotL * dotL;
    float specMask = 0.12 + (d2 * d2) * ((dotL >= 0.0) ? 0.88 : 0.48);
    float3 envLight = rgb * 0.798 + float3(0.535, 0.548, 0.571);
    rgb += envLight * (crispRim * specMask * Params4.w);

    float2 orbNorm = (posDip - orbRect.xy) / max(orbRect.zw, 1.0);
    rgb = saturate(rgb + saturate(1.0 - dot(orbNorm, orbNorm)) * Params5.z);
    return rgb;
}

#include "lens.hlsli"

float3 over(float3 bg, float4 fg) {
    return lerp(bg, fg.rgb, fg.a);
}

// 无实时背景时使用纵向底色、对角光泽和五段掠射微边，不给实时透镜附加描边。
float3 standalone(float3 bg, float2 uv, float edge) {
    // WPF 渐变起终点先映射到实际长宽，再在设备空间投影。
    float2 scale = Params0.xy * Params0.xy;
    float t = dot(uv, scale) / (scale.x + scale.y);
    float4 knots = palette[12];
    float4 face = lerp(palette[0], palette[1], uv.y);
    float4 sheen = lerp(palette[2],palette[3],saturate(t/knots.x));
    sheen = lerp(sheen,palette[4],saturate((t-knots.x)/(knots.y-knots.x)));
    sheen = lerp(sheen,palette[5],saturate((t-knots.y)/(1-knots.y)));
    float3 rgb = over(over(bg,face),sheen);
    float4 rim = lerp(palette[6],palette[7],saturate(t/knots.z));
    rim = lerp(rim,palette[8],saturate((t-knots.z)/(0.5-knots.z)));
    rim = lerp(rim,palette[9],saturate((t-0.5)/(knots.w-0.5)));
    rim = lerp(rim,palette[10],saturate((t-knots.w)/(1-knots.w)));
    float press = saturate(1 - length((uv-0.5) / float2(0.72, 0.85))) * finish.y;
    rgb = lerp(rgb, palette[11].rgb, press * palette[11].a);
    rim.a *= cover(finish.w - edge);
    return over(rgb,rim);
}

float3 feathered(float3 bg, float2 uv, float edge) {
    float2 scale = Params0.xy * Params0.xy;
    float t = saturate(dot((uv - float2(0,0.35))*scale, float2(1,0.30))/(scale.x + scale.y*0.09));
    float4 face = light ? float4(255,255,255,251) : float4(22,23,29,238);
    float b = light ? 0.38 : 0.42;
    float c = light ? 0.74 : 0.78;
    face = lerp(face, light ? float4(248,250,254,230) : float4(18,19,24,204), saturate(t/b));
    face = lerp(face, light ? float4(244,246,251,116) : float4(15,16,21,82), saturate((t-b)/(c-b)));
    face = lerp(face, light ? float4(255,255,255,0) : float4(11,11,14,0), saturate((t-c)/(1-c)));
    float s = dot(uv*scale, float2(1,0.45)) / (scale.x + scale.y*0.2025);
    float sheen = light ? 82 * saturate(1 - s/0.72)
                        : lerp(7, 3, saturate(s/0.44)) * saturate((0.85-s)/0.41);
    float3 rgb = lerp(over(bg, face / 255), 1, sheen / 255);
    float press = saturate(1 - length((uv-0.5) / float2(0.72, 0.85))) * finish.y;
    rgb = lerp(rgb, palette[11].rgb, press * palette[11].a);
    float rim = light ? 0 : lerp(21, 10, saturate(uv.x/0.46)) * saturate((0.84-uv.x)/0.38);
    return lerp(rgb, 1, rim * cover(finish.w - edge) / 255);
}

float4 glass(float4 pixel : SV_Position) : SV_Target {
    float2 p = pixel.xy * dipPerPixel - center;
    float3 bg = scene.Load(int3(pixel.xy, 0)).rgb;
    float shadowAlpha;
    [branch] if (colorPairs > 0) {
        float2 shadowUV = textureUV((pixel.xy - origin - float2(0, floor(shadow.y / dipPerPixel))) * blurScale);
        shadowAlpha = auxiliary.SampleLevel(linearClamp, shadowUV, 0).a;
    } else {
        shadowAlpha = analyticShadow(p);
    }
    float3 under = bg * (1 - shadowAlpha * shadow.z);
    [branch] if (orbMeta.z > 0.5) {
        float2 posDip = pixel.xy * dipPerPixel;
        float edge = dropletSdf(posDip);
        float coverage = cover(edge);
        [branch] if (coverage > 0) {
            float3 rgb = refractDroplet(posDip, edge);
            float2 dust = grain.Load(int3(int2(floor(posDip)) & 255, 0)).rg;
            float3 face8 = round(saturate(rgb) * 255);
            float2 film8 = round(dust * (finish.z * 255));
            rgb = (face8 + film8.x - round(film8.y * face8 / 255)) / 255;
            under = lerp(under, rgb, coverage);
        }
        return float4(lerp(bg, under, fade), 1);
    }
    float edge = contour(p, halfSize, radius);
    // WPF 在轮廓之外还有一次矩形裁剪，非整数 DPI 下两个覆盖率都参与边缘混合。
    float2 box = halfSize - abs(p);
    float coverage = cover(edge) * cover(min(box.x, box.y));
    [branch] if (coverage > 0) {
        float2 uv = saturate(p * Params1.xy + 0.5);
        float3 rgb;
        [branch] if (finish.x == 0) {
            // 原版软件着色器以像素左上角为起点，D3D11 的 SV_Position 位于中心，采样时再补回。
            rgb = refractLens(uv - 0.5 * dipPerPixel * Params1.xy).rgb;
        } else {
            under = lerp(under, light, plateAlpha(p));
            rgb = finish.x == 1 ? standalone(under, uv, edge) : feathered(under, uv, edge);
        }
        float2 dust = grain.Load(int3(int2(uv * Params0.xy) & 255, 0)).rg;
        // WPF 将着色器输出和预乘颗粒分别写入 8 位表面，再做源覆盖混合。
        float3 face8 = round(saturate(rgb) * 255);
        float2 film8 = round(dust * (finish.z * 255));
        rgb = (face8 + film8.x - round(film8.y * face8 / 255)) / 255;
        under = lerp(under, rgb, coverage);
    }
    return float4(lerp(bg, under, fade), 1);
}

// 预乘源覆盖实时玻璃合成（Pill / Panel / Droplet）：不读取 scene 背景，消除最终区域拷贝，
// 配合固定阴影独立缓存时从 t0 采样已模糊阴影，与 glass 通道代数完全等价。
float4 glass_blend(float4 pixel : SV_Position) : SV_Target {
    float2 p = pixel.xy * dipPerPixel - center;
    float2 shadowLocal = (pixel.xy - origin - float2(0, floor(shadow.y / dipPerPixel))) * blurScale;
    float shadowAlpha;
    [branch] if (orbMeta.w > 0.5) {
        float2 shadowUV = clamp(shadowLocal, 0.5, blurSpan - 0.5) / blurSpan;
        shadowAlpha = scene.SampleLevel(linearClamp, shadowUV, 0).a;
    } else if (colorPairs > 0) {
        shadowAlpha = auxiliary.SampleLevel(linearClamp, textureUV(shadowLocal), 0).a;
    } else {
        shadowAlpha = analyticShadow(p);
    }
    float s = shadowAlpha * shadow.z;
    [branch] if (orbMeta.z > 0.5) {
        float2 posDip = pixel.xy * dipPerPixel;
        float edge = dropletSdf(posDip);
        float coverage = cover(edge);
        float3 face = 0;
        [branch] if (coverage > 0) {
            float3 rgb = refractDroplet(posDip, edge);
            float2 dust = grain.Load(int3(int2(floor(posDip)) & 255, 0)).rg;
            float3 face8 = round(saturate(rgb) * 255);
            float2 film8 = round(dust * (finish.z * 255));
            face = (face8 + film8.x - round(film8.y * face8 / 255)) / 255;
        }
        return float4(fade * coverage * face, fade * (coverage + (1.0 - coverage) * s));
    }
    float edge = contour(p, halfSize, radius);
    float2 box = halfSize - abs(p);
    float coverage = cover(edge) * cover(min(box.x, box.y));
    float3 face = 0;
    [branch] if (coverage > 0) {
        float2 uv = saturate(p * Params1.xy + 0.5);
        float3 rgb = refractLens(uv - 0.5 * dipPerPixel * Params1.xy).rgb;
        float2 dust = grain.Load(int3(int2(uv * Params0.xy) & 255, 0)).rg;
        float3 face8 = round(saturate(rgb) * 255);
        float2 film8 = round(dust * (finish.z * 255));
        face = (face8 + film8.x - round(film8.y * face8 / 255)) / 255;
    }
    return float4(fade * coverage * face, fade * (coverage + (1.0 - coverage) * s));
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
    float3 rgb = lerp(disperse(auxiliary, uv, offset), disperse(scene, uv, offset), reveal);
    float crest = exp2(-u*u*42.0) * 0.72;
    float echo = exp2(-(u + 0.38)*(u + 0.38)*22.0);
    float3 tint = light ? float3(0.42, 0.80, 1) : float3(0.92, 0.42, 0.78);
    return float4(saturate(rgb + (tint * (lens*0.36 + echo*0.48) + crest) * fade), 1);
}

// 单通道合成窗口 24 DIP 连续圆角、解析高斯外阴影与暗色亚像素对角描边，省去启动与缩放期全屏模糊烘焙。
float4 chrome(float4 pixel : SV_Position) : SV_Target {
    float2 posDip = pixel.xy * dipPerPixel;
    float2 p = posDip - center;
    float edge = contour(p, halfSize, radius);
    float cov = cover(edge);
    float3 rgb = 0;
    [branch] if (cov > 0) {
        int2 cpos = clamp(int2(pixel.xy) - int2(backdropOrigin), int2(0, 0), int2(extent) - 1);
        rgb = scene.Load(int3(cpos, 0)).rgb * cov;
    }
    float alpha = cov;
    [branch] if (cov < 1.0) {
        float2 sp = p - orbRect.xy;
        float2 plateHalf = max(halfSize - orbRect.z, 0.5);
        float sd = contour(sp, plateHalf, radius);
        float sigma = max(orbRect.w, dipPerPixel * 0.5);
        float shadowAlpha = 0.5 * (1.0 + erfApprox(sd / (1.41421356 * sigma))) * fade;
        alpha = cov + shadowAlpha * (1.0 - cov);
    }
    [branch] if (light < 0.5 && cov > 0 && edge < phase.x + dipPerPixel) {
        float strokeCov = saturate(cov - cover(edge - phase.x));
        float2 uv = saturate((p + halfSize) / max(halfSize * 2.0, 1.0));
        float2 scale = halfSize * halfSize;
        float t = dot(uv, scale) / max(scale.x + scale.y, 1.0);
        float sa = (t <= 0.5)
            ? lerp(phase.y, phase.z, saturate(t * 2.0))
            : lerp(phase.z, phase.w, saturate((t - 0.5) * 2.0));
        float a = sa * strokeCov;
        rgb = a + rgb * (1.0 - a);
        alpha = a + alpha * (1.0 - a);
    }
    return float4(rgb, alpha);
}
