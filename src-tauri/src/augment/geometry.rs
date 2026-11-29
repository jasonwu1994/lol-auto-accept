use image::{Rgb, RgbImage};

pub const CARD_SPACING: f32 = 0.341;
pub const THREE_CARD_OFFSETS: [f32; 3] = [-CARD_SPACING, 0.0, CARD_SPACING];
pub const FOUR_CARD_OFFSETS: [f32; 4] = [
    -1.5 * CARD_SPACING,
    -0.5 * CARD_SPACING,
    0.5 * CARD_SPACING,
    1.5 * CARD_SPACING,
];

/// Calibrated on real zh_TW League of Legends (16:9) augment selection screenshots:
/// title text sits at 0.401H..0.415H while the category badge starts at 0.431H.
pub const TITLE_TOP_RATIO: f32 = 0.390;
pub const TITLE_BOTTOM_RATIO: f32 = 0.425;
pub const TITLE_HALF_WIDTH_RATIO: f32 = 0.120;

/// Full card visual frame ratio (for overlay placement & pixel gate).
pub const CARD_TOP_RATIO: f32 = 0.175;
pub const CARD_BOTTOM_RATIO: f32 = 0.675;
pub const CARD_HALF_WIDTH_RATIO: f32 = 0.148;

/// Band capture bounds for minimal-cost Win32 BitBlt capture.
pub const CAPTURE_BAND_TOP_RATIO: f32 = 0.360;
pub const CAPTURE_BAND_BOTTOM_RATIO: f32 = 0.540;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CardLayout {
    Three,
    Four,
}

impl CardLayout {
    pub fn offsets(self) -> &'static [f32] {
        match self {
            Self::Three => &THREE_CARD_OFFSETS,
            Self::Four => &FOUR_CARD_OFFSETS,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CropRect {
    pub x: u32,
    pub y: u32,
    pub width: u32,
    pub height: u32,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct NormalizedBox {
    pub left: f32,
    pub top: f32,
    pub width: f32,
    pub height: f32,
}

/// Computes pixel rectangles for card title strips given the full game client size `(width, height)`.
/// When `band_top_px` is non-zero, coordinates are shifted relative to a cropped horizontal band.
pub fn title_rects(
    client_width: u32,
    client_height: u32,
    layout: CardLayout,
    band_top_px: u32,
) -> Vec<CropRect> {
    let w = client_width as f32;
    let h = client_height as f32;
    let cx = w * 0.5;
    let y0 = ((TITLE_TOP_RATIO * h).round() as i32 - band_top_px as i32).max(0) as u32;
    let y1 = ((TITLE_BOTTOM_RATIO * h).round() as i32 - band_top_px as i32).max(0) as u32;
    let rect_h = y1.saturating_sub(y0).max(1);

    layout
        .offsets()
        .iter()
        .map(|&offset| {
            let x0 = (cx + (offset - TITLE_HALF_WIDTH_RATIO) * h)
                .round()
                .clamp(0.0, w - 1.0) as u32;
            let x1 = (cx + (offset + TITLE_HALF_WIDTH_RATIO) * h)
                .round()
                .clamp((x0 + 1) as f32, w) as u32;
            CropRect {
                x: x0,
                y: y0,
                width: x1.saturating_sub(x0).max(1),
                height: rect_h,
            }
        })
        .collect()
}

/// Normalized card boxes relative to the game client window `[0.0, 1.0]` for overlay alignment.
pub fn card_boxes(client_width: u32, client_height: u32, layout: CardLayout) -> Vec<NormalizedBox> {
    let w = client_width.max(1) as f32;
    let h = client_height.max(1) as f32;
    let cx = w * 0.5;
    layout
        .offsets()
        .iter()
        .map(|&offset| {
            let left = (cx + (offset - CARD_HALF_WIDTH_RATIO) * h) / w;
            let width = (2.0 * CARD_HALF_WIDTH_RATIO * h) / w;
            NormalizedBox {
                left: left.clamp(0.0, 1.0),
                top: CARD_TOP_RATIO,
                width: width.clamp(0.0, 1.0),
                height: CARD_BOTTOM_RATIO - CARD_TOP_RATIO,
            }
        })
        .collect()
}

pub fn crop_rgb(image: &RgbImage, rect: CropRect) -> RgbImage {
    let max_w = image.width();
    let max_h = image.height();
    let x0 = rect.x.min(max_w.saturating_sub(1));
    let y0 = rect.y.min(max_h.saturating_sub(1));
    let w = rect.width.min(max_w.saturating_sub(x0)).max(1);
    let h = rect.height.min(max_h.saturating_sub(y0)).max(1);

    let mut out = RgbImage::new(w, h);
    for dy in 0..h {
        for dx in 0..w {
            out.put_pixel(dx, dy, *image.get_pixel(x0 + dx, y0 + dy));
        }
    }
    out
}

/// Fast visual pre-filter (< 0.2ms): checks whether bright card borders and dark title interior
/// are present for either a 3-card or 4-card augment selection layout.
pub fn detect_card_layout_gate(
    image: &RgbImage,
    client_width: u32,
    client_height: u32,
    band_top_px: u32,
) -> Option<CardLayout> {
    if client_height < 300 || client_width < 400 {
        return None;
    }
    let score3 = layout_gate_score(
        image,
        client_width,
        client_height,
        CardLayout::Three,
        band_top_px,
    );
    let score4 = layout_gate_score(
        image,
        client_width,
        client_height,
        CardLayout::Four,
        band_top_px,
    );
    if score4 >= 3 && score4 > score3 {
        Some(CardLayout::Four)
    } else if score3 >= 2 {
        Some(CardLayout::Three)
    } else {
        None
    }
}

fn pixel_luma(Rgb([r, g, b]): Rgb<u8>) -> f32 {
    0.299 * r as f32 + 0.587 * g as f32 + 0.114 * b as f32
}

fn layout_gate_score(
    image: &RgbImage,
    client_width: u32,
    client_height: u32,
    layout: CardLayout,
    band_top_px: u32,
) -> usize {
    let w = client_width as f32;
    let h = client_height as f32;
    let cx = w * 0.5;
    let img_w = image.width();
    let img_h = image.height();

    let sample_ys = [0.40_f32, 0.45_f32, 0.50_f32];
    let mut matched_cards = 0usize;

    for &offset in layout.offsets() {
        let mut border_sum = 0.0_f32;
        let mut border_cnt = 0_u32;
        let mut inner_sum = 0.0_f32;
        let mut inner_cnt = 0_u32;

        for &yr in &sample_ys {
            let y_abs = (yr * h).round() as i32;
            let y_rel = y_abs - band_top_px as i32;
            if y_rel < 0 || y_rel as u32 >= img_h {
                continue;
            }
            let y = y_rel as u32;

            // Sample bright vertical borders on left & right edges of the card frame (~±0.130H..±0.148H)
            for side in [-1.0_f32, 1.0_f32] {
                let mut side_max = 0.0_f32;
                for step in 0..5 {
                    let frac = 0.128 + step as f32 * 0.005;
                    let x = (cx + (offset + side * frac) * h).round() as i32;
                    if x >= 0 && (x as u32) < img_w {
                        side_max = side_max.max(pixel_luma(*image.get_pixel(x as u32, y)));
                    }
                }
                border_sum += side_max;
                border_cnt += 1;
            }

            // Sample dark interior near card left/right margins (~±0.095H..±0.110H)
            for side in [-1.0_f32, 1.0_f32] {
                let x = (cx + (offset + side * 0.102) * h).round() as i32;
                if x >= 0 && (x as u32) < img_w {
                    inner_sum += pixel_luma(*image.get_pixel(x as u32, y));
                    inner_cnt += 1;
                }
            }
        }

        if border_cnt > 0 && inner_cnt > 0 {
            let border_avg = border_sum / border_cnt as f32;
            let inner_avg = inner_sum / inner_cnt as f32;
            // Augment cards always have bright metallic/prismatic/gold/silver borders (>90)
            // surrounding a dark card interior (<65) with strong contrast (>=35).
            if border_avg >= 90.0 && inner_avg <= 65.0 && (border_avg - inner_avg) >= 35.0 {
                matched_cards += 1;
            }
        }
    }

    matched_cards
}

/// Computes a lightweight grayscale fingerprint over the title strips to skip redundant OCR frames.
pub fn title_strip_signature(crops: &[RgbImage]) -> Vec<u8> {
    let mut sig = Vec::with_capacity(crops.len() * 32 * 8);
    for crop in crops {
        let w = crop.width().max(1);
        let h = crop.height().max(1);
        for gy in 0..8_u32 {
            let y = ((gy * h) / 8).min(h - 1);
            for gx in 0..32_u32 {
                let x = ((gx * w) / 32).min(w - 1);
                sig.push(pixel_luma(*crop.get_pixel(x, y)) as u8);
            }
        }
    }
    sig
}

pub fn signature_mean_diff(a: &[u8], b: &[u8]) -> f32 {
    if a.len() != b.len() || a.is_empty() {
        return f32::MAX;
    }
    let sum: u64 = a
        .iter()
        .zip(b.iter())
        .map(|(&x, &y)| x.abs_diff(y) as u64)
        .sum();
    sum as f32 / a.len() as f32
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    #[test]
    fn real_zh_tw_screenshot_passes_three_card_gate() {
        let path = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../testdata/augment-ocr/zh-tw-prismatic-3cards.jpg");
        if !path.is_file() {
            return;
        }
        let img = image::open(&path).unwrap().to_rgb8();
        let layout = detect_card_layout_gate(&img, img.width(), img.height(), 0);
        assert_eq!(layout, Some(CardLayout::Three));
        let rects = title_rects(img.width(), img.height(), CardLayout::Three, 0);
        assert_eq!(rects.len(), 3);
        for r in rects {
            assert!(r.width > 100 && r.height >= 16);
        }
    }
}
