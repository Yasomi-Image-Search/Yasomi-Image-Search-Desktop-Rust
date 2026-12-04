fn luminance(color: slint::Color) -> f64 {
    let channel = |v: u8| {
        let s = f64::from(v) / 255.;
        if s <= 0.04045 {
            s / 12.92
        } else {
            ((s + 0.055) / 1.055).powf(2.4)
        }
    };
    channel(color.red()) * 0.2126 + channel(color.green()) * 0.7152 + channel(color.blue()) * 0.0722
}
pub fn primary(accent: slint::Color) -> (slint::Color, slint::Color) {
    let background = if accent == slint::Color::from_rgb_u8(139, 92, 246) {
        slint::Color::from_rgb_u8(124, 58, 237)
    } else {
        accent
    };
    let l = luminance(background);
    let foreground = if (l + 0.05) / 0.05 >= 1.05 / (l + 0.05) {
        0
    } else {
        255
    };
    (
        background,
        slint::Color::from_rgb_u8(foreground, foreground, foreground),
    )
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn primary_text_meets_contrast_for_default_and_custom_accents() {
        assert_eq!(
            primary(slint::Color::from_rgb_u8(139, 92, 246)).0,
            slint::Color::from_rgb_u8(124, 58, 237)
        );
        for r in (0..=255).step_by(17) {
            for g in (0..=255).step_by(17) {
                for b in (0..=255).step_by(17) {
                    let (bg, fg) = primary(slint::Color::from_rgb_u8(r, g, b));
                    let (a, b) = (luminance(bg), luminance(fg));
                    assert!((a.max(b) + 0.05) / (a.min(b) + 0.05) >= 4.5);
                }
            }
        }
    }
}
