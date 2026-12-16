//! Offline TOTP provisioning. Only the desktop camera sends a bounded
//! grayscale frame over IPC. Decoded QR contents stay in the native process.
use image::{DynamicImage, ImageDecoder, ImageFormat, ImageReader, Limits};
use std::io::Cursor;
use vault_core::{Error, Result};
use zeroize::{Zeroize, Zeroizing};

pub(super) const MAX_IMAGE: u64 = 8 * 1024 * 1024;
const MAX_PIXELS: u64 = 8 * 1024 * 1024;
const MAX_ALLOC: u64 = 40 * 1024 * 1024;

pub(super) fn decode(bytes: &[u8]) -> Result<Zeroizing<Vec<u8>>> {
    if bytes.is_empty() || bytes.len() as u64 > MAX_IMAGE {
        return Err(Error::Invalid);
    }
    let format = image::guess_format(bytes).map_err(|_| Error::Invalid)?;
    if !matches!(format, ImageFormat::Png | ImageFormat::Jpeg) {
        return Err(Error::Invalid);
    }
    let mut limits = Limits::default();
    limits.max_image_width = Some(4096);
    limits.max_image_height = Some(4096);
    limits.max_alloc = Some(MAX_ALLOC);
    let mut reader = ImageReader::with_format(Cursor::new(bytes), format);
    reader.limits(limits);
    let decoder = reader.into_decoder().map_err(|_| Error::Invalid)?;
    let (w, h) = decoder.dimensions();
    if w.min(h) < 21
        || u64::from(w) * u64::from(h) > MAX_PIXELS
        || decoder.total_bytes() > MAX_ALLOC
    {
        return Err(Error::Invalid);
    }
    let image = DynamicImage::from_decoder(decoder).map_err(|_| Error::Invalid)?;
    let pixels = if image.color().has_alpha() {
        // Screenshots may have transparent margins. Composite over white.
        let mut pairs = Zeroizing::new(image.into_luma_alpha8().into_raw());
        for i in 0..pairs.len() / 2 {
            let luma = u16::from(pairs[2 * i]);
            let alpha = u16::from(pairs[2 * i + 1]);
            pairs[i] = (255 - (255 - luma) * alpha / 255) as u8;
        }
        let len = pairs.len() / 2;
        pairs[len..].zeroize();
        pairs.truncate(len);
        pairs
    } else {
        Zeroizing::new(image.into_luma8().into_raw())
    };
    identify(w, h, &pixels)?.ok_or(Error::Invalid)
}

// Check the dimensions and encoded length before allocating anything. The
// desktop camera downsamples the full view to at most 720 pixels per side.
pub(super) fn frame(width: u32, height: u32, luma: &str) -> Result<Option<Zeroizing<Vec<u8>>>> {
    if !(21..=720).contains(&width) || !(21..=720).contains(&height) {
        return Err(Error::Invalid);
    }
    let count = (width * height) as usize;
    if data_encoding::BASE64.encode_len(count) != luma.len() {
        return Err(Error::Invalid);
    }
    let mut pixels = Zeroizing::new(vec![0; count.div_ceil(3) * 3]);
    let len = data_encoding::BASE64
        .decode_mut(luma.as_bytes(), &mut pixels)
        .map_err(|_| Error::Invalid)?;
    frame_bytes(width, height, &pixels[..len])
}

// Android hands its camera's luminance plane directly to the same decoder.
pub(super) fn frame_bytes(
    width: u32,
    height: u32,
    pixels: &[u8],
) -> Result<Option<Zeroizing<Vec<u8>>>> {
    if !(21..=1280).contains(&width)
        || !(21..=1280).contains(&height)
        || (width * height) as usize != pixels.len()
    {
        return Err(Error::Invalid);
    }
    identify(width, height, pixels)
}

// In a live preview a blurred or partial code is normal. Keep looking until
// one can be decoded, but never choose between multiple visible candidates.
fn identify(w: u32, h: u32, pixels: &[u8]) -> Result<Option<Zeroizing<Vec<u8>>>> {
    let mut scanner = quircs::Quirc::default();
    let mut codes = scanner.identify(w as usize, h as usize, pixels);
    let first = codes.next();
    let single = codes.next().is_none();
    scanner.pixels.zeroize();
    if !single {
        return Err(Error::Invalid);
    }
    Ok(first
        .and_then(|code| code.ok()?.decode().ok())
        .map(|data| Zeroizing::new(data.payload)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::GrayImage;

    // Public RFC 6238 test key, encoded as a QR matrix with a four-module border.
    const URI: &str = "otpauth://totp/Example%3Aalice?secret=GEZDGNBVGY3TQOJQGEZDGNBVGY3TQOJQ";
    fn screenshot(copies: u32, format: ImageFormat) -> Vec<u8> {
        let rows = include_str!("qr-test.txt").lines().collect::<Vec<_>>();
        let side = rows.len() as u32 * 5;
        let image = GrayImage::from_fn(side * copies, side, |x, y| {
            let dark = rows[(y / 5) as usize].as_bytes()[((x % side) / 5) as usize] == b'1';
            image::Luma([if dark { 0 } else { 255 }])
        });
        let mut buffer = Cursor::new(Vec::new());
        image.write_to(&mut buffer, format).unwrap();
        buffer.into_inner()
    }

    #[test]
    fn local_screenshots_are_not_sent_to_the_editor() {
        for format in [ImageFormat::Png, ImageFormat::Jpeg] {
            let data = decode(&screenshot(1, format)).unwrap();
            assert_eq!(&data[..], URI.as_bytes());
        }
    }

    #[test]
    fn camera_frames_share_the_image_decoder_and_reject_ambiguous_input() {
        for copies in [1, 2] {
            let pixels = image::load_from_memory(&screenshot(copies, ImageFormat::Png))
                .unwrap()
                .into_luma8();
            let (w, h) = pixels.dimensions();
            let raw = frame_bytes(w, h, pixels.as_raw());
            let encoded = frame(w, h, &data_encoding::BASE64.encode(pixels.as_raw()));
            for result in [raw, encoded] {
                if copies == 1 {
                    assert_eq!(&result.unwrap().unwrap()[..], URI.as_bytes());
                } else {
                    assert!(matches!(result, Err(Error::Invalid)));
                }
            }
        }
    }

    #[test]
    fn rotated_code_in_a_landscape_sensor_frame_needs_no_orientation_metadata() {
        let qr = image::load_from_memory(&screenshot(1, ImageFormat::Png))
            .unwrap()
            .into_luma8();
        let mut view = GrayImage::from_pixel(640, 480, image::Luma([192]));
        image::imageops::replace(&mut view, &image::imageops::rotate90(&qr), 160, 104);
        let payload = frame_bytes(640, 480, view.as_raw()).unwrap().unwrap();
        assert_eq!(&payload[..], URI.as_bytes());
    }

    #[test]
    fn empty_view_is_retryable_but_malformed_camera_buffers_are_rejected() {
        let white = vec![255; 25 * 25];
        let input = data_encoding::BASE64.encode(&white);
        assert!(frame(25, 25, &input).unwrap().is_none());
        assert!(frame(u32::MAX, u32::MAX, &input).is_err());
        assert!(frame(1, 625, &input).is_err());
        assert!(frame(721, 25, &input).is_err());
        assert!(frame(25, 25, &"!".repeat(input.len())).is_err());
        assert!(frame(25, 25, &data_encoding::BASE64.encode(&[0; 627])).is_err());
        assert!(frame_bytes(1281, 25, &white).is_err());
        assert!(frame_bytes(25, 24, &white).is_err());
    }

    #[test]
    fn ambiguous_damaged_or_oversized_images_are_rejected() {
        assert!(decode(&screenshot(2, ImageFormat::Png)).is_err());
        assert!(decode(&screenshot(1, ImageFormat::Jpeg)[..16]).is_err());
        assert!(decode(b"not a code").is_err());
        let mut buffer = Cursor::new(Vec::new());
        GrayImage::new(4097, 21)
            .write_to(&mut buffer, ImageFormat::Png)
            .unwrap();
        assert!(decode(&buffer.into_inner()).is_err());
    }
}
