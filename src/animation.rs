//! Explicit native GIF/WebP frames: Slint Image itself does not animate media.
use image::{AnimationDecoder, ImageDecoder};
use std::{io::Cursor, time::Duration};

pub struct Frame {
    pub width: u32,
    pub height: u32,
    pub pixels: Vec<u8>,
    pub delay: Duration,
}
pub fn decode(bytes: &[u8]) -> Result<Vec<Frame>, String> {
    decode_bounded(bytes, 800, 32 * 1024 * 1024, 120)
}
pub fn decode_preview(bytes: &[u8]) -> Result<Vec<Frame>, String> {
    decode_bounded(bytes, 240, 4 * 1024 * 1024, 60)
}
fn decode_bounded(
    bytes: &[u8],
    side: u32,
    budget: usize,
    count: usize,
) -> Result<Vec<Frame>, String> {
    let format = image::guess_format(bytes).map_err(|e| e.to_string())?;
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(2048);
    limits.max_image_height = Some(2048);
    limits.max_alloc = Some(32 * 1024 * 1024);
    match format {
        image::ImageFormat::Gif => {
            let mut decoder = image::codecs::gif::GifDecoder::new(Cursor::new(bytes))
                .map_err(|e| e.to_string())?;
            decoder.set_limits(limits).map_err(|e| e.to_string())?;
            collect(decoder.into_frames(), side, budget, count)
        }
        image::ImageFormat::WebP => {
            let mut decoder = image::codecs::webp::WebPDecoder::new(Cursor::new(bytes))
                .map_err(|e| e.to_string())?;
            if !decoder.has_animation() {
                return Ok(vec![]);
            }
            decoder.set_limits(limits).map_err(|e| e.to_string())?;
            collect(decoder.into_frames(), side, budget, count)
        }
        _ => Ok(vec![]),
    }
}
fn collect(
    frames: image::Frames<'_>,
    side: u32,
    budget: usize,
    count: usize,
) -> Result<Vec<Frame>, String> {
    let mut output = Vec::new();
    let mut used = 0usize;
    for frame in frames.take(count + 1) {
        if output.len() == count {
            return Err(format!("Animation exceeds {count}-frame playback budget"));
        }
        let frame = frame.map_err(|e| e.to_string())?;
        let (n, d) = frame.delay().numer_denom_ms();
        let delay = Duration::from_millis((n as u64 / d.max(1) as u64).clamp(20, 10000));
        let image = image::DynamicImage::ImageRgba8(frame.into_buffer())
            .thumbnail(side, side)
            .into_rgba8();
        used = used.saturating_add(image.as_raw().len());
        if used > budget {
            return Err("Animation exceeds decoded playback budget".into());
        }
        output.push(Frame {
            width: image.width(),
            height: image.height(),
            pixels: image.into_raw(),
            delay,
        });
    }
    Ok(output)
}

pub struct Playback {
    pub frames: Vec<Frame>,
    pub position: usize,
    pub deadline: std::time::Instant,
    pub media_index: usize,
    pub generation: u64,
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn gif_frames_have_distinct_pixels_and_delays() {
        let mut bytes = Vec::new();
        {
            let mut encoder = image::codecs::gif::GifEncoder::new(&mut bytes);
            for (color, ms) in [([255, 0, 0, 255], 40), ([0, 0, 255, 255], 90)] {
                let image = image::RgbaImage::from_pixel(2, 2, image::Rgba(color));
                encoder
                    .encode_frame(image::Frame::from_parts(
                        image,
                        0,
                        0,
                        image::Delay::from_numer_denom_ms(ms, 1),
                    ))
                    .unwrap();
            }
        }
        let frames = decode(&bytes).unwrap();
        assert_eq!(frames.len(), 2);
        assert_ne!(frames[0].pixels, frames[1].pixels);
        assert_eq!(frames[0].delay, Duration::from_millis(40));
        assert_eq!(frames[1].delay, Duration::from_millis(90));
        let previews = decode_preview(&bytes).unwrap();
        assert_eq!(previews.len(), 2);
        assert_ne!(previews[0].pixels, previews[1].pixels);
        assert!(previews.iter().all(|p| p.width <= 240 && p.height <= 240));
    }
    #[test]
    fn invalid_animation_fails() {
        assert!(decode(b"not an image").is_err());
    }
}
