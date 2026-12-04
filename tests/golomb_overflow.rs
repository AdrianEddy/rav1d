//! Regression test: a coefficient's Golomb code of 32 zero bits.
//!
//! `read_golomb` counts up to 32 leading zero bits, then reads as many value
//! bits after the implicit leading 1, which 32 shifts move out of the `u32`: 32
//! zero value bits leave it at 0, and its `val - 1` panicked "attempt to
//! subtract with overflow" with overflow checks. dav1d's `read_golomb` computes
//! in `unsigned`, where it wraps to `UINT_MAX`, and its callers take that value
//! (`+ 15`, then `& 0xfffff`), as rav1d's builds without overflow checks did;
//! the frame then decodes.
//!
//! The input is `data/still_64x48.obu`, a 64x48 8-bit 4:2:0 still (a temporal
//! delimiter, a sequence header and a frame), with three bytes changed (found
//! by fuzzing an AVIF decode through the C API, then minimized): the sequence
//! header's byte 5 makes its frames 8x62 and monochrome, with 128x128
//! superblocks, and what follows from bytes 19 and 20 of the frame OBU on
//! decodes into a DC coefficient whose Golomb code is 32 zero bits.

use std::mem::MaybeUninit;
use std::ptr::{self, NonNull};

use rav1d::include::dav1d::data::Dav1dData;
use rav1d::include::dav1d::dav1d::{Dav1dContext, Dav1dLogger, Dav1dSettings};
use rav1d::include::dav1d::picture::Dav1dPicture;
use rav1d::{
    dav1d_close, dav1d_data_create, dav1d_data_unref, dav1d_default_settings, dav1d_get_picture,
    dav1d_open, dav1d_picture_unref, dav1d_send_data, Dav1dResult, Rav1dError,
};

const STILL: &[u8] = include_bytes!("data/still_64x48.obu");

/// The changes to `STILL`, `(offset, value)`: one in the sequence header
/// (offsets 4 to 12), two in the frame OBU's payload (from 16 on).
const CHANGES: [(usize, u8); 3] = [(5, 0x49), (19, 0xFA), (20, 0xAC)];

/// Decodes `data` with one frame context: the picture's width, height and bit
/// depth, or the error.
fn decode(data: &[u8]) -> Result<(i32, i32, i32), Dav1dResult> {
    let mut settings = MaybeUninit::<Dav1dSettings>::uninit();
    // SAFETY: `dav1d_default_settings` writes every field.
    let mut settings = unsafe {
        dav1d_default_settings(NonNull::from(&mut settings).cast());
        settings.assume_init()
    };
    settings.n_threads = 1;
    settings.max_frame_delay = 1;
    // SAFETY: no callback, so nothing is logged.
    settings.logger = unsafe { Dav1dLogger::new(None, None) };
    let mut context = None::<Dav1dContext>;
    // SAFETY: both pointers are to live locals.
    let opened = unsafe {
        dav1d_open(
            Some(NonNull::from(&mut context)),
            Some(NonNull::from(&mut settings)),
        )
    };
    assert_eq!(opened, Dav1dResult(0));

    let mut coded = Dav1dData::default();
    // SAFETY: `coded` is a live, default `Dav1dData`.
    let buffer = unsafe { dav1d_data_create(Some(NonNull::from(&mut coded)), data.len()) };
    assert!(!buffer.is_null());
    // SAFETY: `buffer` holds `data.len()` writable bytes, apart from `data`.
    unsafe { ptr::copy_nonoverlapping(data.as_ptr(), buffer, data.len()) };

    let again = Dav1dResult::from(Err::<(), _>(Rav1dError::TryAgain));
    let mut picture = Dav1dPicture::default();
    let decoded = loop {
        if coded.sz > 0 {
            // SAFETY: `context` is open, `coded` is live.
            let sent = unsafe { dav1d_send_data(context, Some(NonNull::from(&mut coded))) };
            if sent.0 < 0 && sent != again {
                break Err(sent);
            }
        }
        // SAFETY: `context` is open, `picture` is a live, default `Dav1dPicture`.
        let got = unsafe { dav1d_get_picture(context, Some(NonNull::from(&mut picture))) };
        if got == again && coded.sz > 0 {
            continue;
        }
        break if got.0 < 0 {
            Err(got)
        } else {
            Ok((picture.p.w, picture.p.h, picture.p.bpc))
        };
    };
    // SAFETY: each is live and released once; `context` is open until here.
    unsafe {
        dav1d_picture_unref(Some(NonNull::from(&mut picture)));
        dav1d_data_unref(Some(NonNull::from(&mut coded)));
        dav1d_close(Some(NonNull::from(&mut context)));
    }
    decoded
}

#[test]
fn a_golomb_code_of_32_zero_bits_wraps_as_in_dav1d() {
    let mut damaged = STILL.to_vec();
    for (at, value) in CHANGES {
        assert_ne!(damaged[at], value);
        damaged[at] = value;
    }
    assert_eq!(decode(&damaged), Ok((8, 62, 8)));
}
