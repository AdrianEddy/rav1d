use super::get_gmv_2d;
use crate::include::dav1d::headers::{
    Rav1dFrameHeader, Rav1dWarpedMotionParams, Rav1dWarpedMotionType,
};

/// A global motion vector rounded to a whole pixel (`force_integer_mv`, which
/// turns `hp` off), from an affine model whose vector for the block is 32766:
/// the largest zoom a frame header codes (`matrix[2]` is 0x10000 + 2 * 4096)
/// and a 4x4 block at x = 32764, in a frame at least 32768 pixels wide, where
/// `get_gmv_2d`'s `x` is 32765 and its vector `((8192 * 32765 + 8192) >> 14) << 1`.
/// dav1d rounds that as `int` to 32768 and stores it in its `int16_t`, which
/// wraps to `i16::MIN`; rav1d's `+ 3` in `i16` panicked "attempt to add with
/// overflow" with overflow checks.
#[test]
fn a_whole_pixel_global_motion_vector_past_i16_wraps_as_in_dav1d() {
    let gmv = Rav1dWarpedMotionParams {
        r#type: Rav1dWarpedMotionType::Affine,
        matrix: [0, 0, 0x10000 + 2 * 4096, 0, 0, 0x10000],
        abcd: Default::default(),
    };
    let hdr = Rav1dFrameHeader {
        force_integer_mv: true,
        hp: false,
        ..Default::default()
    };
    let (bx4, by4, bw4, bh4) = (32764 / 4, 0, 1, 1);
    let mv = get_gmv_2d(&gmv, bx4, by4, bw4, bh4, &hdr);
    assert_eq!((mv.y, mv.x), (0, i16::MIN));
    // One block to the left the vector is 32762, which rounds to 32760.
    let mv = get_gmv_2d(&gmv, bx4 - 1, by4, bw4, bh4, &hdr);
    assert_eq!((mv.y, mv.x), (0, 32760));
}
