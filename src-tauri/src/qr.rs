//! Offline TOTP provisioning. No URI, source file path or bitmap crosses IPC.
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
    let mut scanner = quircs::Quirc::default();
    let mut codes = scanner.identify(w as usize, h as usize, &pixels);
    let first = codes.next();
    let single = codes.next().is_none();
    scanner.pixels.zeroize();
    if !single {
        return Err(Error::Invalid);
    }
    let code = first.and_then(|v| v.ok()).ok_or(Error::Invalid)?;
    let data = code.decode().map_err(|_| Error::Invalid)?;
    Ok(Zeroizing::new(data.payload))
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
