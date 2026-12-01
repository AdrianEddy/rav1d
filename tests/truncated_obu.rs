//! Regression test: an OBU cut inside its size field, through
//! `dav1d_parse_sequence_header`.
//!
//! The size field reads past the end of the data, which leaves the bit reader's
//! `bits_left` below zero, as dav1d's `int` is; `parse_seq_hdr` then starts by
//! taking `GetBits::pos`, which subtracted `bits_left` as a `usize`: "attempt to
//! subtract with overflow" with overflow checks. dav1d's `dav1d_get_bits_pos` is
//! `unsigned` arithmetic, which counts the bits read past the end.

use std::mem::MaybeUninit;
use std::ptr::NonNull;

use rav1d::include::dav1d::headers::Dav1dSequenceHeader;
use rav1d::{dav1d_parse_sequence_header, Dav1dResult, Rav1dError};

/// A sequence header OBU (type 1) with `obu_has_size_field` set, and nothing after
/// its header byte.
const CUT_IN_ITS_SIZE_FIELD: &[u8] = &[0x0A];

#[test]
fn a_sequence_header_cut_inside_its_size_field_is_invalid() {
    let mut header = MaybeUninit::<Dav1dSequenceHeader>::uninit();
    // SAFETY: `header` is a live local the call may write; the data is a live,
    // non-empty slice the call only reads.
    let parsed = unsafe {
        dav1d_parse_sequence_header(
            Some(NonNull::from(&mut header).cast()),
            Some(NonNull::from(CUT_IN_ITS_SIZE_FIELD).cast()),
            CUT_IN_ITS_SIZE_FIELD.len(),
        )
    };
    assert_eq!(
        parsed,
        Dav1dResult::from(Err::<(), _>(Rav1dError::InvalidArgument))
    );
}
