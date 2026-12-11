//! Renders `assets/icons/ralphy.svg` into the three state icons the tray
//! carries, as 32x32 RGBA bytes, so the binary holds no image decoder.

use std::path::{Path, PathBuf};

use resvg::{tiny_skia, usvg};

const SIZE: u16 = 32;
const SVG: &str = "../../assets/icons/ralphy.svg";
/// Squared radius of the starting icon's hole, in half pixels from the center:
/// (0.45 x half the size x 2)^2 = 14.4^2, rounded down because the test is on integers.
const HOLE_RADIUS_SQUARED_HALF_PIXELS: i32 = 207;

fn main() -> Result<(), String> {
    println!("cargo:rerun-if-changed={SVG}");
    println!("cargo:rerun-if-changed=build.rs");
    let out = PathBuf::from(std::env::var("OUT_DIR").map_err(|e| format!("OUT_DIR: {e}"))?);
    let on = render(Path::new(SVG))?;
    let off = grey(&on);
    let starting = with_hole(&off);
    for (name, bytes) in [("on", on), ("starting", starting), ("off", off)] {
        let path = out.join(format!("{name}.rgba"));
        std::fs::write(&path, bytes).map_err(|e| format!("write {}: {e}", path.display()))?;
    }
    Ok(())
}

/// Straight (not premultiplied) RGBA bytes of the SVG scaled to `SIZE`.
fn render(svg: &Path) -> Result<Vec<u8>, String> {
    let data = std::fs::read(svg).map_err(|e| format!("read {}: {e}", svg.display()))?;
    let tree = usvg::Tree::from_data(
        &data,
        &usvg::Options::default(),
        &usvg::Resolvers::default(),
    )
    .map_err(|e| format!("parse {}: {e}", svg.display()))?;
    let mut pixmap =
        tiny_skia::Pixmap::new(u32::from(SIZE), u32::from(SIZE)).ok_or("the icon size is zero")?;
    let scale = f32::from(SIZE) / tree.size().width().max(tree.size().height());
    let transform = tiny_skia::Transform::from_scale(scale, scale);
    resvg::render(&tree, transform, &mut pixmap.as_mut());
    let mut bytes = Vec::with_capacity(usize::from(SIZE) * usize::from(SIZE) * 4);
    for pixel in pixmap.pixels() {
        let c = pixel.demultiply();
        bytes.extend_from_slice(&[c.red(), c.green(), c.blue(), c.alpha()]);
    }
    Ok(bytes)
}

/// Each pixel gets its luminance as red, green and blue; alpha stays.
fn grey(rgba: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(rgba.len());
    for &[r, g, b, a] in rgba.as_chunks::<4>().0 {
        let sum = 299 * u32::from(r) + 587 * u32::from(g) + 114 * u32::from(b);
        let luma = u8::try_from(sum / 1000).unwrap_or(u8::MAX);
        out.extend_from_slice(&[luma, luma, luma, a]);
    }
    out
}

/// Alpha 0 inside a centered disc.
fn with_hole(rgba: &[u8]) -> Vec<u8> {
    let side = i32::from(SIZE);
    let mut out = rgba.to_vec();
    for (index, pixel) in out.as_chunks_mut::<4>().0.iter_mut().enumerate() {
        let index = i32::try_from(index).unwrap_or(i32::MAX);
        let dx = 2 * (index % side) + 1 - side;
        let dy = 2 * (index / side) + 1 - side;
        if dx * dx + dy * dy <= HOLE_RADIUS_SQUARED_HALF_PIXELS {
            pixel[3] = 0;
        }
    }
    out
}
