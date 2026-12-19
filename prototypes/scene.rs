// Fixed-resolution test pattern. The same RGBA bytes feed both software renderers.
pub const WIDTH: u32 = 720;
pub const HEIGHT: u32 = 450;
pub const SHOTS: [[i32; 4]; 3] = [[100, 0, 0, 0], [165, -32, 12, 10], [225, 28, -18, -10]];

pub fn render([zoom, pan, tilt, exposure]: [i32; 4]) -> Vec<u8> {
    let mut pixels = Vec::with_capacity((WIDTH * HEIGHT * 4) as usize);
    let scale = 100. / zoom as f32;
    for row in 0..HEIGHT {
        for col in 0..WIDTH {
            let u = (col as f32 - 360.) / 450.;
            let v = (row as f32 - 225.) / 450.;
            let x = u * scale + pan as f32 / 200.;
            let y = v * scale - tilt as f32 / 200.;
            let mut rgb;

            let t = (y * 1.65 + 0.8).clamp(0., 1.);
            rgb = [63. + 193. * t, 114. + 81. * t, 142. + 11. * t];
            if (x + 0.245).hypot(y + 0.16) < 0.093 {
                rgb = [255., 244., 204.];
            }
            for (i, color) in [
                [163., 134., 139.],
                [103., 106., 128.],
                [55., 79., 101.],
                [22., 55., 68.],
                [9., 34., 42.],
            ]
            .into_iter()
            .enumerate()
            {
                let k = i as f32;
                let a = x + k * 1.73;
                let ridge = 0.078 * (a * 6.).sin()
                    + 0.044 * (a * 13.).cos()
                    + 0.021 * (a * 28.).sin()
                    + 0.008 * (a * 72.).cos()
                    + 0.004 * (a * 151.).sin();
                let edge = k * 0.098 - 0.03 + ridge;
                if y > edge {
                    rgb = color.map(|c| c + (y - edge).min(0.18) * 78.);
                }
            }
            if ((u.abs() - 0.2667).abs() < 0.0012 || (v.abs() - 0.1667).abs() < 0.0012)
                || (u.abs() < 0.028 && v.abs() < 0.002)
                || (v.abs() < 0.028 && u.abs() < 0.002)
            {
                rgb = rgb.map(|c| c * 0.68 + 80.);
            }
            let gain = 1. + exposure as f32 / 100.;
            pixels.extend(rgb.map(|c| (c * gain) as u8));
            pixels.push(255);
        }
    }
    pixels
}
