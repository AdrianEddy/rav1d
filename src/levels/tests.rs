use super::Mv;

/// An inter block's vector with `i16::MIN` in a component: a damaged stream's
/// reference of -16384 and coded difference of -16384 sum to it without
/// overflowing, in a frame wide or tall enough that the reference isn't clamped
/// nearer. The extended candidates negate a neighbour's vector when its
/// reference lies on the other side of the current frame, or for a compound
/// block when it is neither of the block's references. dav1d negates as `int`
/// and stores the result back, which leaves `i16::MIN` as it was; `-` panicked
/// "attempt to negate with overflow" with overflow checks.
#[test]
fn negating_i16_min_wraps_as_in_dav1d() {
    let negated = -Mv { y: i16::MIN, x: 3 };
    assert_eq!((negated.y, negated.x), (i16::MIN, -3));
    let negated = -Mv {
        y: -16384,
        x: i16::MIN,
    };
    assert_eq!((negated.y, negated.x), (16384, i16::MIN));
}
