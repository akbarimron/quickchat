//! Build script: generates the original multi-resolution QuickChat Windows `.ico`
//! (emerald rounded chat bubble with a crisp white lightning bolt) and embeds it
//! as the executable's primary Win32 icon resource (ID 1).

use std::env;
use std::fs;
use std::io::Cursor;
use std::path::{Path, PathBuf};
use std::process::Command;

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    if env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }

    let out_dir = PathBuf::from(env::var("OUT_DIR").expect("OUT_DIR"));
    let ico_path = out_dir.join("quickchat.ico");
    let rc_path = out_dir.join("quickchat.rc");
    let res_path = out_dir.join("quickchat.res");

    let ico_bytes = build_ico(&[16, 24, 32, 48, 64, 256]);
    fs::write(&ico_path, ico_bytes).expect("write quickchat.ico");

    let rc_contents = format!(
        "1 ICON \"{}\"\n",
        ico_path.to_string_lossy().replace('\\', "\\\\")
    );
    fs::write(&rc_path, rc_contents).expect("write quickchat.rc");

    if let Some(rc_exe) = find_rc_exe() {
        let status = Command::new(&rc_exe)
            .args([
                "/nologo",
                "/fo",
                res_path.to_str().unwrap(),
                rc_path.to_str().unwrap(),
            ])
            .status();
        if let Ok(st) = status {
            if st.success() && res_path.exists() {
                println!("cargo:rustc-link-arg-bins={}", res_path.display());
            }
        }
    }
}

fn find_rc_exe() -> Option<PathBuf> {
    if let Ok(st) = Command::new("rc.exe").arg("/?").output() {
        if st.status.success() || !st.stdout.is_empty() || !st.stderr.is_empty() {
            return Some(PathBuf::from("rc.exe"));
        }
    }
    let kits = Path::new(r"C:\Program Files (x86)\Windows Kits\10\bin");
    let mut versions: Vec<PathBuf> = fs::read_dir(kits)
        .ok()?
        .flatten()
        .map(|e| e.path().join("x64").join("rc.exe"))
        .filter(|p| p.is_file())
        .collect();
    versions.sort();
    versions.pop()
}

fn build_ico(sizes: &[u32]) -> Vec<u8> {
    let mut pngs: Vec<(u32, Vec<u8>)> = Vec::with_capacity(sizes.len());
    for &sz in sizes {
        let rgba = render_icon_rgba(sz);
        let img = image::RgbaImage::from_raw(sz, sz, rgba).expect("rgba image");
        let mut buf = Cursor::new(Vec::new());
        img.write_to(&mut buf, image::ImageFormat::Png)
            .expect("encode png");
        pngs.push((sz, buf.into_inner()));
    }

    let count = pngs.len() as u16;
    let mut out = Vec::new();
    out.extend_from_slice(&0u16.to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes());
    out.extend_from_slice(&count.to_le_bytes());

    let mut offset = 6u32 + (count as u32) * 16;
    for (sz, data) in &pngs {
        let dim = if *sz >= 256 { 0u8 } else { *sz as u8 };
        out.push(dim);
        out.push(dim);
        out.push(0);
        out.push(0);
        out.extend_from_slice(&1u16.to_le_bytes());
        out.extend_from_slice(&32u16.to_le_bytes());
        out.extend_from_slice(&(data.len() as u32).to_le_bytes());
        out.extend_from_slice(&offset.to_le_bytes());
        offset += data.len() as u32;
    }
    for (_, data) in &pngs {
        out.extend_from_slice(data);
    }
    out
}

/// Anti-aliased SDF renderer for the original QuickChat badge (green chat bubble + lightning bolt).
fn render_icon_rgba(size: u32) -> Vec<u8> {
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
                    let c = sample_icon(u, v);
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

/// Original QuickChat mark: emerald squircle chat badge with bottom-left tail and crisp white lightning bolt.
fn sample_icon(x: f32, y: f32) -> [f32; 4] {
    let d_box = sd_rounded_box(x, y + 0.04, 0.82, 0.74, 0.34);
    let d_tail = sd_triangle(x, y, (-0.54, 0.56), (-0.78, 0.88), (-0.16, 0.68)) - 0.03;
    let d_bubble = d_box.min(d_tail);

    if d_bubble > 0.025 {
        return [0.0, 0.0, 0.0, 0.0];
    }

    let alpha = ((-d_bubble) / 0.025).clamp(0.0, 1.0);
    // Emerald gradient (#28D870 -> #149956)
    let grad = ((y + 0.85) / 1.7).clamp(0.0, 1.0);
    let bg_r = (40.0 + (20.0 - 40.0) * grad) / 255.0;
    let bg_g = (216.0 + (153.0 - 216.0) * grad) / 255.0;
    let bg_b = (112.0 + (86.0 - 112.0) * grad) / 255.0;

    // Crisp white lightning bolt (two sharp interlocking triangles for "Quick"Chat)
    let bx = x;
    let by = y + 0.04;
    let d_top = sd_triangle(bx, by, (0.14, -0.48), (-0.34, 0.08), (0.04, 0.08));
    let d_bot = sd_triangle(bx, by, (-0.14, 0.48), (0.34, -0.08), (-0.04, -0.08));
    let d_bolt = d_top.min(d_bot) - 0.025;
    let bolt_alpha = ((-d_bolt) / 0.022).clamp(0.0, 1.0);

    let rr = bg_r * (1.0 - bolt_alpha) + bolt_alpha;
    let gg = bg_g * (1.0 - bolt_alpha) + bolt_alpha;
    let bb = bg_b * (1.0 - bolt_alpha) + bolt_alpha;
    [rr, gg, bb, alpha]
}
