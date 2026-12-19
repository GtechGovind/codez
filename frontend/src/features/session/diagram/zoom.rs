//! The numbers behind zooming a diagram, apart from the drawing, so that they can be tested.
//!
//! A zoom of 1 shows a diagram at its own size. Offsets are those of GPUI: 0 at the start, negative when
//! scrolled.

/// The smallest and the largest zoom.
pub const MIN_ZOOM: f32 = 0.25;
pub const MAX_ZOOM: f32 = 8.0;
/// What one press of + or − does.
pub const STEP: f32 = 1.25;
/// Where a double click zooms to, from the zoom that fits.
pub const DOUBLE_CLICK: f32 = 2.0;
/// The largest side of a picture that GPUI can keep, in pixels of the screen.
const MAX_TEXTURE: f32 = 8192.0;

pub fn clamp(zoom: f32) -> f32 {
    zoom.clamp(MIN_ZOOM, MAX_ZOOM)
}

/// The zoom at which a diagram of `width` fills `room` in the chat: never larger than its own size, and
/// never smaller than `smallest`, so that its text can still be read.
pub fn fit_width(width: f32, room: f32, smallest: f32) -> f32 {
    if width <= 0.0 || room <= 0.0 {
        return 1.0;
    }
    (room / width).clamp(smallest.min(1.0), 1.0)
}

/// The zoom at which the whole diagram fits into `room`, as large as it can be up to twice its size.
pub fn fit_into(size: (f32, f32), room: (f32, f32)) -> f32 {
    if size.0 <= 0.0 || size.1 <= 0.0 || room.0 <= 0.0 || room.1 <= 0.0 {
        return 1.0;
    }
    clamp((room.0 / size.0).min(room.1 / size.1).min(2.0))
}

/// The scroll offset on one axis that keeps the point under the pointer in place when the picture grows
/// by `factor`. `pointer` is measured from the start of the frame.
pub fn anchored(offset: f32, pointer: f32, factor: f32) -> f32 {
    let point = pointer - offset;
    (pointer - point * factor).min(0.0)
}

/// How much a turn of the wheel zooms. Up, which GPUI gives as a positive delta, zooms in.
pub fn wheel_factor(delta_y: f32) -> f32 {
    (delta_y * 0.01).exp().clamp(0.5, 2.0)
}

/// How much a step of a pinch on the trackpad zooms. GPUI gives 0.1 for 10 % larger.
pub fn pinch_factor(delta: f32) -> f32 {
    (1.0 + delta).clamp(0.5, 2.0)
}

/// How sharp the picture must be drawn: 1 for the picture as GPUI draws it, at twice its own size, or 2, 4
/// or 8 for a sharper one. `pixels` is how many screen pixels one pixel of the diagram takes at this zoom,
/// and `side` the larger side of the diagram.
pub fn sharpness(pixels: f32, side: f32) -> u32 {
    let mut sharpness = 1;
    while sharpness < 8 && pixels > 2.0 * sharpness as f32 && 4.0 * sharpness as f32 * side <= MAX_TEXTURE {
        sharpness *= 2;
    }
    sharpness
}

/// `125%`
pub fn percent(zoom: f32) -> String {
    format!("{}%", (zoom * 100.0).round())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_wide_diagram_shrinks_only_so_far() {
        assert_eq!(fit_width(500.0, 1000.0, 0.6), 1.0, "never larger than its own size");
        assert_eq!(fit_width(1000.0, 800.0, 0.6), 0.8);
        assert_eq!(fit_width(2000.0, 800.0, 0.6), 0.6, "it scrolls then");
    }

    #[test]
    fn the_whole_diagram_fits_into_the_window() {
        assert_eq!(fit_into((1000.0, 500.0), (500.0, 500.0)), 0.5);
        assert_eq!(fit_into((100.0, 100.0), (1000.0, 1000.0)), 2.0, "a small one grows only twice");
    }

    #[test]
    fn the_point_under_the_pointer_stays() {
        // The pointer is 100 into the frame, which is scrolled by 50: it is over the point 150.
        let offset = anchored(-50.0, 100.0, 2.0);
        assert_eq!(100.0 - offset, 300.0, "the point 150 is now at 300, still under the pointer");
        assert_eq!(anchored(0.0, 0.0, 2.0), 0.0, "zooming at the start keeps the start");
        assert_eq!(anchored(-10.0, 0.0, 0.5), -5.0);
    }

    #[test]
    fn zoom_stays_within_its_limits() {
        assert_eq!(clamp(100.0), MAX_ZOOM);
        assert_eq!(clamp(0.0), MIN_ZOOM);
        assert!(wheel_factor(10.0) > 1.0 && wheel_factor(-10.0) < 1.0);
        assert_eq!(pinch_factor(0.1), 1.1);
        assert_eq!(percent(1.25), "125%");
    }

    #[test]
    fn a_large_zoom_draws_a_sharper_picture() {
        assert_eq!(sharpness(2.0, 500.0), 1, "GPUI's own picture is sharp enough");
        assert_eq!(sharpness(3.0, 500.0), 2);
        assert_eq!(sharpness(16.0, 500.0), 8);
        assert_eq!(sharpness(16.0, 1500.0), 2, "larger is too large for a texture");
    }
}
