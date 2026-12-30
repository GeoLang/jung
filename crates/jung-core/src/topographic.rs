//! Topographic symbology: hypsometric tinting.

use jung_style::Color;

/// Hypsometric tinting: map elevation to a color ramp.
pub fn hypsometric_color(elevation: f64, min_elev: f64, max_elev: f64) -> Color {
    let t = ((elevation - min_elev) / (max_elev - min_elev)).clamp(0.0, 1.0);

    // Standard hypsometric scale: green → yellow → brown → white
    if t < 0.25 {
        let s = t / 0.25;
        Color::rgb(
            (40.0 + s * 150.0) as u8,
            (140.0 + s * 70.0) as u8,
            (40.0 + s * 20.0) as u8,
        )
    } else if t < 0.5 {
        let s = (t - 0.25) / 0.25;
        Color::rgb(
            (190.0 + s * 50.0) as u8,
            (210.0 - s * 60.0) as u8,
            (60.0 + s * 20.0) as u8,
        )
    } else if t < 0.75 {
        let s = (t - 0.5) / 0.25;
        Color::rgb(
            (240.0 - s * 40.0) as u8,
            (150.0 - s * 50.0) as u8,
            (80.0 + s * 50.0) as u8,
        )
    } else {
        let s = (t - 0.75) / 0.25;
        Color::rgb(
            (200.0 + s * 55.0) as u8,
            (100.0 + s * 155.0) as u8,
            (130.0 + s * 125.0) as u8,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hypsometric_low_is_green() {
        let c = hypsometric_color(0.0, 0.0, 1000.0);
        assert!(c.g > c.r); // greenish at low elevations
    }

    #[test]
    fn hypsometric_high_is_bright() {
        let c = hypsometric_color(1000.0, 0.0, 1000.0);
        // Top of ramp is white-ish
        assert!(c.r > 200);
        assert!(c.g > 200);
    }
}
