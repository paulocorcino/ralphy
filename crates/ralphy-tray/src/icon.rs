//! The three state icons, rendered from the product SVG by `build.rs`.

use crate::controller::Shown;

/// The width and the height of each icon, in pixels.
pub(crate) const SIDE: u32 = 32;

/// `SIDE` x `SIDE` pixels of straight RGBA, row by row.
pub(crate) fn rgba(shown: Shown) -> &'static [u8] {
    match shown {
        Shown::On => include_bytes!(concat!(env!("OUT_DIR"), "/on.rgba")),
        Shown::Starting => include_bytes!(concat!(env!("OUT_DIR"), "/starting.rgba")),
        Shown::Off => include_bytes!(concat!(env!("OUT_DIR"), "/off.rgba")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ALL: [Shown; 3] = [Shown::On, Shown::Starting, Shown::Off];
    const SIZE: usize = 32;

    /// Inside the disc of radius 0.45 x 16 = 7.2 pixels around the center, on pixel centers.
    fn in_hole(pixel: usize) -> bool {
        let dx = (2 * (pixel % SIZE) + 1).abs_diff(SIZE);
        let dy = (2 * (pixel / SIZE) + 1).abs_diff(SIZE);
        dx * dx + dy * dy <= 207
    }

    #[test]
    fn each_state_icon_is_32_by_32_rgba() {
        for shown in ALL {
            assert_eq!(rgba(shown).len(), SIZE * SIZE * 4, "{shown:?}");
        }
    }

    #[test]
    fn the_on_icon_keeps_the_colors_of_the_svg() {
        let colored = rgba(Shown::On)
            .as_chunks::<4>()
            .0
            .iter()
            .any(|&[r, g, b, a]| a == 255 && !(r == g && g == b));
        assert!(colored);
    }

    #[test]
    fn the_off_and_starting_icons_are_grey() {
        for shown in [Shown::Off, Shown::Starting] {
            let pixels = rgba(shown).as_chunks::<4>().0;
            assert!(pixels.iter().all(|&[r, g, b, _]| r == g && g == b));
        }
    }

    #[test]
    fn the_starting_icon_has_a_hole() {
        let (off, starting) = (rgba(Shown::Off), rgba(Shown::Starting));
        for pixel in 0..SIZE * SIZE {
            let at = pixel * 4..pixel * 4 + 4;
            if in_hole(pixel) {
                assert_eq!(starting[at][3], 0, "pixel {pixel}");
            } else {
                assert_eq!(starting[at.clone()], off[at], "pixel {pixel}");
            }
        }
    }
}
