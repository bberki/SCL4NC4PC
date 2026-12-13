//! Where the flyout goes on screen.

/// Top-left corner that puts a window of `size` at the bottom-right of `work_area`
/// (left, top, right, bottom), `margin` pixels from the right and bottom edges.
pub fn flyout_position(
    work_area: (i32, i32, i32, i32),
    size: (i32, i32),
    margin: i32,
) -> (i32, i32) {
    let (_, _, right, bottom) = work_area;
    (right - margin - size.0, bottom - margin - size.1)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn flyout_sits_bottom_right() {
        assert_eq!(
            flyout_position((0, 0, 1920, 1032), (360, 170), 12),
            (1548, 850)
        );
    }

    #[test]
    fn flyout_respects_offset_work_area() {
        assert_eq!(
            flyout_position((1920, 0, 3840, 1080), (360, 170), 12),
            (3468, 898)
        );
    }
}
