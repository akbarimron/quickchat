//! Procedural high-DPI QuickChat icon generator (original emerald chat bubble + lightning bolt)
//! used for the native window titlebar, taskbar icon, and Windows system tray.

use winit::window::Icon;

/// Build a crisp RGBA icon buffer (`size x size`) matching the embedded executable icon.
pub fn render_icon_rgba(size: u32, unread_badge: bool) -> Vec<u8> {
    let mut buf = vec![0u8; (size * size * 4) as usize];
    let s = size as f32;
    let samples = 4;

    for py in 0..size {
        for px in 0..size {
            let mut acc = [0.0f32; 4];
            for sy in 0..samples {
                for sx in 0..samples {
                    let u = ((px as f32 + (sx as f32 + 0.5) / samples as f32) / s) * 2.0 - 1.0;
                    let v = ((py as f32 + (sy as f32 + 0.5) / samples as f32) / s) * 2.0 - 1.0;
                    let c = sample_icon(u, v, unread_badge);
                    let a = c[3];
                    acc[0] += c[0] * a;
                    acc[1] += c[1] * a;
                    acc[2] += c[2] * a;
                    acc[3] += a;
                }
            }
            let n = (samples * samples) as f32;
            let a = (acc[3] / n).clamp(0.0, 1.0);
            let idx = ((py * size + px) * 4) as usize;
            if a > 1e-4 {
                buf[idx] = ((acc[0] / acc[3]).clamp(0.0, 1.0) * 255.0).round() as u8;
                buf[idx + 1] = ((acc[1] / acc[3]).clamp(0.0, 1.0) * 255.0).round() as u8;
                buf[idx + 2] = ((acc[2] / acc[3]).clamp(0.0, 1.0) * 255.0).round() as u8;
                buf[idx + 3] = (a * 255.0).round() as u8;
            }
        }
    }
    buf
}

pub fn window_icon(unread_badge: bool) -> Option<Icon> {
    let rgba = render_icon_rgba(64, unread_badge);
    Icon::from_rgba(rgba, 64, 64).ok()
}

fn sd_rounded_box(px: f32, py: f32, bx: f32, by: f32, r: f32) -> f32 {
    let qx = px.abs() - bx + r;
    let qy = py.abs() - by + r;
    let outside = (qx.max(0.0).powi(2) + qy.max(0.0).powi(2)).sqrt();
    let inside = qx.max(qy).min(0.0);
    outside + inside - r
}

fn sd_triangle(px: f32, py: f32, p0: (f32, f32), p1: (f32, f32), p2: (f32, f32)) -> f32 {
    let e0 = (p1.0 - p0.0, p1.1 - p0.1);
    let e1 = (p2.0 - p1.0, p2.1 - p1.1);
    let e2 = (p0.0 - p2.0, p0.1 - p2.1);
    let v0 = (px - p0.0, py - p0.1);
    let v1 = (px - p1.0, py - p1.1);
    let v2 = (px - p2.0, py - p2.1);

    let pq = |v: (f32, f32), e: (f32, f32)| -> f32 {
        let t = ((v.0 * e.0 + v.1 * e.1) / (e.0 * e.0 + e.1 * e.1)).clamp(0.0, 1.0);
        let dx = v.0 - e.0 * t;
        let dy = v.1 - e.1 * t;
        dx * dx + dy * dy
    };
    let d = pq(v0, e0).min(pq(v1, e1)).min(pq(v2, e2)).sqrt();
    let s = (e0.0 * e2.1 - e0.1 * e2.0).signum();
    let c0 = s * (v0.0 * e0.1 - v0.1 * e0.0);
    let c1 = s * (v1.0 * e1.1 - v1.1 * e1.0);
    let c2 = s * (v2.0 * e2.1 - v2.1 * e2.0);
    if c0 >= 0.0 && c1 >= 0.0 && c2 >= 0.0 {
        -d
    } else {
        d
    }
}

fn sample_icon(x: f32, y: f32, unread_badge: bool) -> [f32; 4] {
    let d_box = sd_rounded_box(x, y + 0.04, 0.82, 0.74, 0.34);
    let d_tail = sd_triangle(x, y, (-0.54, 0.56), (-0.78, 0.88), (-0.16, 0.68)) - 0.03;
    let d_bubble = d_box.min(d_tail);

    let mut base = if d_bubble <= 0.025 {
        let alpha = ((-d_bubble) / 0.025).clamp(0.0, 1.0);
        let grad = ((y + 0.85) / 1.7).clamp(0.0, 1.0);
        let bg_r = (40.0 + (20.0 - 40.0) * grad) / 255.0;
        let bg_g = (216.0 + (153.0 - 216.0) * grad) / 255.0;
        let bg_b = (112.0 + (86.0 - 112.0) * grad) / 255.0;

        let bx = x;
        let by = y + 0.04;
        let d_top = sd_triangle(bx, by, (0.14, -0.48), (-0.34, 0.08), (0.04, 0.08));
        let d_bot = sd_triangle(bx, by, (-0.14, 0.48), (0.34, -0.08), (-0.04, -0.08));
        let d_bolt = d_top.min(d_bot) - 0.025;
        let bolt_alpha = ((-d_bolt) / 0.022).clamp(0.0, 1.0);

        [
            bg_r * (1.0 - bolt_alpha) + bolt_alpha,
            bg_g * (1.0 - bolt_alpha) + bolt_alpha,
            bg_b * (1.0 - bolt_alpha) + bolt_alpha,
            alpha,
        ]
    } else {
        [0.0, 0.0, 0.0, 0.0]
    };

    if unread_badge {
        let bx = 0.58f32;
        let by = -0.58f32;
        let d_dot = ((x - bx).powi(2) + (y - by).powi(2)).sqrt();
        if d_dot < 0.36 {
            let dot_a = ((0.36 - d_dot) / 0.03).clamp(0.0, 1.0);
            let inner = ((0.27 - d_dot) / 0.03).clamp(0.0, 1.0);
            let cr = 1.0 * (1.0 - inner) + (0.94 * inner);
            let cg = 1.0 * (1.0 - inner) + (0.27 * inner);
            let cb = 1.0 * (1.0 - inner) + (0.27 * inner);
            let out_a = dot_a + base[3] * (1.0 - dot_a);
            if out_a > 1e-4 {
                base[0] = (cr * dot_a + base[0] * base[3] * (1.0 - dot_a)) / out_a;
                base[1] = (cg * dot_a + base[1] * base[3] * (1.0 - dot_a)) / out_a;
                base[2] = (cb * dot_a + base[2] * base[3] * (1.0 - dot_a)) / out_a;
                base[3] = out_a;
            }
        }
    }

    base
}
