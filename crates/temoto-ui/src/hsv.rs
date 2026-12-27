//! Hue, saturation and value: the coordinates of the color picker.

/// `h` in degrees (0..360), `s` and `v` from 0 to 1.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Hsv {
    pub h: f32,
    pub s: f32,
    pub v: f32,
}

impl Hsv {
    /// Clamps every component into its range.
    pub fn new(h: f32, s: f32, v: f32) -> Self {
        Self {
            h: h.clamp(0.0, 360.0),
            s: s.clamp(0.0, 1.0),
            v: v.clamp(0.0, 1.0),
        }
    }

    pub fn from_rgb(color: [u8; 3]) -> Self {
        let [r, g, b] = color.map(|c| f32::from(c) / 255.0);
        let max = r.max(g).max(b);
        let delta = max - r.min(g).min(b);
        let hue = if delta <= f32::EPSILON {
            0.0
        } else if (max - r).abs() <= f32::EPSILON {
            60.0 * ((g - b) / delta).rem_euclid(6.0)
        } else if (max - g).abs() <= f32::EPSILON {
            60.0 * ((b - r) / delta + 2.0)
        } else {
            60.0 * ((r - g) / delta + 4.0)
        };
        let saturation = if max <= f32::EPSILON {
            0.0
        } else {
            delta / max
        };
        Self::new(hue, saturation, max)
    }

    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "channels are rounded values clamped to 0..=255"
    )]
    pub fn to_rgb(self) -> [u8; 3] {
        let chroma = self.v * self.s;
        let sector = (self.h % 360.0) / 60.0;
        let second = chroma * (1.0 - (sector % 2.0 - 1.0).abs());
        let (r, g, b) = match sector {
            s if s < 1.0 => (chroma, second, 0.0),
            s if s < 2.0 => (second, chroma, 0.0),
            s if s < 3.0 => (0.0, chroma, second),
            s if s < 4.0 => (0.0, second, chroma),
            s if s < 5.0 => (second, 0.0, chroma),
            _ => (chroma, 0.0, second),
        };
        let lightest = self.v - chroma;
        [r, g, b].map(|c| ((c + lightest) * 255.0).round().clamp(0.0, 255.0) as u8)
    }

    /// The fully saturated, fully bright color of this hue.
    pub fn pure_hue(self) -> [u8; 3] {
        Self::new(self.h, 1.0, 1.0).to_rgb()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn primaries_and_secondaries_convert_both_ways() {
        for (color, hue) in [
            ([255, 0, 0], 0.0),
            ([255, 255, 0], 60.0),
            ([0, 255, 0], 120.0),
            ([0, 255, 255], 180.0),
            ([0, 0, 255], 240.0),
            ([255, 0, 255], 300.0),
        ] {
            let hsv = Hsv::from_rgb(color);
            assert!((hsv.h - hue).abs() < 0.01, "{color:?}: {hsv:?}");
            assert!((hsv.s - 1.0).abs() < 0.01 && (hsv.v - 1.0).abs() < 0.01);
            assert_eq!(hsv.to_rgb(), color);
        }
    }

    #[test]
    fn colors_survive_a_round_trip() {
        for color in [[0xe4, 0x57, 0x2e], [0x16, 0x18, 0x1d], [0xff, 0xc8, 0x61]] {
            assert_eq!(Hsv::from_rgb(color).to_rgb(), color);
        }
    }

    #[test]
    fn grays_have_no_saturation_and_black_no_value() {
        let gray = Hsv::from_rgb([0x80; 3]);
        assert!(gray.s.abs() < f32::EPSILON);
        assert_eq!(gray.to_rgb(), [0x80; 3]);
        assert!(Hsv::from_rgb([0; 3]).v.abs() < f32::EPSILON);
        assert_eq!(Hsv::new(200.0, 0.7, 0.0).to_rgb(), [0; 3]);
    }

    #[test]
    fn components_are_clamped_and_hue_360_wraps_to_red() {
        let hsv = Hsv::new(400.0, 2.0, -1.0);
        assert_eq!((hsv.h, hsv.s, hsv.v), (360.0, 1.0, 0.0));
        assert_eq!(Hsv::new(360.0, 1.0, 1.0).to_rgb(), [255, 0, 0]);
    }
}
