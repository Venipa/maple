//! NV12, what the OS decoders hand out, to the BGRA a GPUI image takes, scaled down to the size
//! it is drawn at in the same pass so a 1080p picture never costs more than the slot it fills.

use super::{Frame, Nv12};

/// The picture as BGRA, at most `fit` (width, height) in pixels with its shape kept. A zero
/// `fit` keeps the decoded size. Colours follow BT.709 at limited range, which is what YouTube
/// encodes music videos in.
pub fn to_bgra(picture: &Nv12<'_>, fit: (u32, u32)) -> Frame {
    let (width, height) = fitted(picture.width, picture.height, fit);
    let mut bgra = vec![0u8; width as usize * height as usize * 4];
    for row in 0..height as usize {
        let source_row = row * picture.height as usize / height as usize;
        let luma = &picture.y[source_row * picture.y_stride..];
        let chroma = &picture.uv[(source_row / 2) * picture.uv_stride..];
        let out = &mut bgra[row * width as usize * 4..(row + 1) * width as usize * 4];
        for (column, pixel) in out.as_chunks_mut::<4>().0.iter_mut().enumerate() {
            let source = column * picture.width as usize / width as usize;
            let y = i32::from(luma[source]) - 16;
            let u = i32::from(chroma[source & !1]) - 128;
            let v = i32::from(chroma[(source & !1) + 1]) - 128;
            let c = 298 * y;
            pixel[0] = clamp((c + 541 * u + 128) >> 8);
            pixel[1] = clamp((c - 55 * u - 136 * v + 128) >> 8);
            pixel[2] = clamp((c + 459 * v + 128) >> 8);
            pixel[3] = 255;
        }
    }
    Frame {
        pts: picture.pts,
        width,
        height,
        bgra,
    }
}

/// The size a `width` by `height` picture is drawn at to fit inside `fit`, never larger than
/// it was decoded.
fn fitted(width: u32, height: u32, fit: (u32, u32)) -> (u32, u32) {
    let (most_width, most_height) = fit;
    if most_width == 0 || most_height == 0 || (width <= most_width && height <= most_height) {
        return (width.max(1), height.max(1));
    }
    let scale = f64::min(
        f64::from(most_width) / f64::from(width),
        f64::from(most_height) / f64::from(height),
    );
    (
        ((f64::from(width) * scale).round() as u32).max(1),
        ((f64::from(height) * scale).round() as u32).max(1),
    )
}

fn clamp(value: i32) -> u8 {
    value.clamp(0, 255) as u8
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::*;

    #[test]
    fn a_picture_shrinks_to_its_slot_keeping_its_shape() {
        assert_eq!(fitted(1280, 720, (640, 640)), (640, 360));
        assert_eq!(fitted(640, 360, (1920, 1080)), (640, 360));
        assert_eq!(fitted(1280, 720, (0, 0)), (1280, 720));
    }

    #[test]
    fn video_white_and_black_come_out_white_and_black() {
        let y = [235u8, 16, 235, 16];
        let uv = [128u8, 128];
        let picture = Nv12 {
            pts: Duration::ZERO,
            width: 2,
            height: 2,
            y: &y,
            y_stride: 2,
            uv: &uv,
            uv_stride: 2,
        };
        let frame = to_bgra(&picture, (0, 0));
        assert_eq!(&frame.bgra[..8], &[255, 255, 255, 255, 0, 0, 0, 255]);
    }
}
