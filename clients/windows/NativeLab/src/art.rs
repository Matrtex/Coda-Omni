// 离线演示用的原创风景纹理与封面取色背景，全程无需联网。
use windows::core::Result;
use windows::Win32::Graphics::Direct2D::{Common::*, *};
use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM;

const COLORS: [[u32; 4]; 6] = [
    [0x42152a, 0xf54226, 0xffb468, 0x150c1c],
    [0x073039, 0x417f87, 0xffe5b5, 0x081624],
    [0x331755, 0xb56994, 0xffc28e, 0x1e1138],
    [0x112754, 0x507cd3, 0xf3ccc0, 0x0c1535],
    [0x632435, 0xd07449, 0xf5d8a4, 0x301122],
    [0x06372e, 0x70a68c, 0xfce499, 0x0b252d],
];

fn rgb(v: u32) -> [f32; 3] {
    [(v & 255) as f32, ((v >> 8) & 255) as f32, (v >> 16) as f32]
}
fn mix(a: [f32; 3], b: [f32; 3], k: f32) -> [f32; 3] {
    std::array::from_fn(|i| a[i] + (b[i] - a[i]) * k.clamp(0., 1.))
}
fn ridge(x: f32, k: f32) -> f32 {
    let t = x * 6.0 + k;
    t.sin() * 0.065 + (2.3 * t).sin() * 0.034 + (5.8 * t).cos() * 0.016 + (17. * t).cos() * 0.004
}
pub fn texture(dc: &ID2D1DeviceContext, index: usize, backdrop: bool) -> Result<ID2D1Bitmap1> {
    let id = index % COLORS.len();
    let [sky, glow, sun, dark] = COLORS[id].map(rgb);
    let n = if backdrop { 192 } else { 384 };
    let mut pixels = Vec::<u8>::with_capacity(n * n * 4);
    let mut seed = 8273_u32;
    for j in 0..n {
        let y = j as f32 / n as f32;
        for i in 0..n {
            let x = i as f32 / n as f32;
            seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
            let grain = (seed >> 24) as f32 / 255. - 0.5;
            let col = if backdrop {
                let upper = ((x - 0.82).powi(2) * 3.
                    + (y - 0.07).powi(2) * 1.8
                    + (x * 11. + y * 7.).cos() * 0.048)
                    .max(0.);
                let lower = ((x - 0.18).powi(2) * 2. + (y - 1.24).powi(2)) * 5.;
                let tint = mix(
                    mix(dark, glow, 0.48 * (-lower).exp()),
                    sun,
                    0.34 * (-3. * upper).exp(),
                );
                mix(tint, [2., 3., 6.], 0.28)
            } else {
                let sx = 0.65 - 0.29 * (id % 2) as f32;
                let sy = 0.37 + 0.04 * (id % 3) as f32;
                let r = ((x - sx).powi(2) + (y - sy).powi(2)).sqrt();
                let mut c = mix(sky, glow, y * 1.4 + x * 0.16);
                c = mix(c, sun, 0.66 * (-4. * r).exp());
                if r < 0.113 {
                    c = mix([255., 255., 253.], sun, (y - sy) * 5. + 0.46);
                }
                for layer in 0..5 {
                    let k = layer as f32;
                    let horizon = 0.485 + k * 0.085 + ridge(x, 1.37 * k + id as f32 * 2.);
                    if y > horizon {
                        c = mix(glow, dark, 0.28 + 0.145 * k + (y - horizon) * 0.44);
                    }
                }
                if id.is_multiple_of(2) && y > 0.707 {
                    let d = (x - sx).abs() / (0.05 + (y - 0.707) * 0.28);
                    let stripe = ((j as f32 * 1.6).cos() + grain * 0.68).max(0.);
                    c = mix(
                        mix(dark, glow, 0.47 - (y - 0.707) * 1.64),
                        sun,
                        (-d).exp() * stripe * 1.6,
                    );
                    if y > 0.91 + ridge(x * 0.7, 4.) {
                        c = dark
                    }
                }
                c
            };
            for v in col {
                pixels.push((v + grain * if backdrop { 3. } else { 13. }).clamp(0., 255.) as u8);
            }
            pixels.push(255);
        }
    }
    let props = D2D1_BITMAP_PROPERTIES1 {
        pixelFormat: D2D1_PIXEL_FORMAT {
            format: DXGI_FORMAT_B8G8R8A8_UNORM,
            alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
        },
        dpiX: 96.,
        dpiY: 96.,
        ..Default::default()
    };
    let n = n as u32;
    unsafe {
        dc.CreateBitmap(
            D2D_SIZE_U {
                width: n,
                height: n,
            },
            Some(pixels.as_ptr().cast()),
            n * 4,
            &props,
        )
    }
}
