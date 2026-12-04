//! Regression test: an intra block copy motion vector whose reference and coded
//! difference sum past `i16`.
//!
//! `read_mv_residual` added the coded difference to the reference motion vector
//! as `i16`: "attempt to add with overflow" with overflow checks. In a
//! conforming stream every vector is below 1 << 14 in magnitude (the spec's
//! `is_mv_valid`), and a difference is at most 1 << 14, so the sum fits; in a
//! damaged one the reference can lie further out: an intra block copy vector is
//! clipped to the decoded part of its tile, which in a frame more than 2048
//! pixels wide can be more than 1 << 14 eighths of a pixel away, and a later
//! block takes it as its reference. dav1d adds as `int` and stores the sum in
//! its `int16_t` vector, which wraps, as rav1d's builds without overflow checks
//! did; the frame then fails to decode, an error rather than a panic.
//!
//! The first input is `data/still_64x48.obu`, a 64x48 8-bit 4:2:0 still (a
//! temporal delimiter, a sequence header and a frame), with twelve bytes changed
//! (found by fuzzing an AVIF decode through the C API, then minimized): the
//! sequence header codes 2480x1 frames, 10-bit, with 128x128 superblocks; the
//! frame header codes a render size, after which `allow_intrabc` reads as set;
//! and the tile data codes the vectors. It reaches the sum when rav1d decodes
//! with its x86-64 assembly (the default features); without the assembly it
//! answers the same error without reaching it. The second input, one of dav1d's
//! own oss-fuzz inputs (an intra block copy too), reaches it either way.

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

/// The changes to `STILL`, `(offset, value)`.
const CHANGES: [(usize, u8); 12] = [
    // The sequence header (offsets 4 to 12): 12 bits of frame width and 2 of
    // height, then a width of 2480 and a height of 1; what follows is read two
    // bits later, so 128x128 superblocks and `high_bitdepth`.
    (5, 0xEC),
    (6, 0x66),
    // The frame header's first byte: `render_and_frame_size_different`, so
    // 32 bits of render size come before `allow_intrabc`, which reads as 1.
    (16, 0x50),
    // The tile data.
    (84, 0xE8),
    (87, 0x14),
    (95, 0xF0),
    (99, 0x6D),
    (108, 0xF1),
    (114, 0x6D),
    (125, 0x38),
    (134, 0x56),
    (142, 0x34),
];

/// An IVF file of dav1d's oss-fuzz corpus (`tests/libfuzzer/dav1d_fuzzer.c`'s
/// input), on which rav1d panicked at the same sum.
const OSS_FUZZ: &[u8] = include_bytes!(
    "dav1d-test-data/oss-fuzz/asan/clusterfuzz-testcase-minimized-dav1d_fuzzer-5739751889436672"
);

/// The frames of an IVF file as `dav1d_fuzzer.c` reads them: a 32-byte file
/// header, then frames of a 12-byte header (the size, little-endian, in its
/// first 4 bytes) and the size's bytes, up to one that doesn't fit.
fn ivf_frames(mut ivf: &[u8]) -> Vec<&[u8]> {
    let mut frames = Vec::new();
    ivf = &ivf[32..];
    while ivf.len() >= 12 {
        let size = u32::from_le_bytes(ivf[..4].try_into().unwrap()) as usize;
        ivf = &ivf[12..];
        if size > ivf.len() {
            break;
        }
        frames.push(&ivf[..size]);
        ivf = &ivf[size..];
    }
    frames
}

/// Decodes `frames` in order with one frame context, as `dav1d_fuzzer.c` does
/// (each frame sent until rav1d has taken it all, a picture taken after each
/// send), but stopping at the first error: the last picture's width, height and
/// bit depth, or that error.
fn decode(frames: &[&[u8]]) -> Result<(i32, i32, i32), Dav1dResult> {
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

    let again = Dav1dResult::from(Err::<(), _>(Rav1dError::TryAgain));
    let mut decoded = Err(again);
    'frames: for frame in frames.iter().filter(|frame| !frame.is_empty()) {
        let mut coded = Dav1dData::default();
        // SAFETY: `coded` is a live, default `Dav1dData`.
        let buffer = unsafe { dav1d_data_create(Some(NonNull::from(&mut coded)), frame.len()) };
        assert!(!buffer.is_null());
        // SAFETY: `buffer` holds `frame.len()` writable bytes, apart from `frame`.
        unsafe { ptr::copy_nonoverlapping(frame.as_ptr(), buffer, frame.len()) };
        while coded.sz > 0 {
            // SAFETY: `context` is open, `coded` is live.
            let sent = unsafe { dav1d_send_data(context, Some(NonNull::from(&mut coded))) };
            let mut picture = Dav1dPicture::default();
            let got = if sent.0 < 0 && sent != again {
                sent
            } else {
                // SAFETY: `context` is open, `picture` is a live, default `Dav1dPicture`.
                unsafe { dav1d_get_picture(context, Some(NonNull::from(&mut picture))) }
            };
            if got == Dav1dResult(0) {
                decoded = Ok((picture.p.w, picture.p.h, picture.p.bpc));
            }
            // SAFETY: `picture` is live and released once.
            unsafe { dav1d_picture_unref(Some(NonNull::from(&mut picture))) };
            if got.0 < 0 && got != again {
                decoded = Err(got);
                // SAFETY: `coded` is live and released once.
                unsafe { dav1d_data_unref(Some(NonNull::from(&mut coded))) };
                break 'frames;
            }
        }
    }
    // SAFETY: `context` is open until here.
    unsafe { dav1d_close(Some(NonNull::from(&mut context))) };
    decoded
}

#[test]
fn the_undamaged_still_decodes() {
    assert_eq!(decode(&[STILL]), Ok((64, 48, 8)));
}

#[test]
fn an_intra_block_copy_vector_past_i16_wraps_as_in_dav1d() {
    let mut damaged = STILL.to_vec();
    for (at, value) in CHANGES {
        assert_ne!(damaged[at], value);
        damaged[at] = value;
    }
    assert_eq!(
        decode(&[&damaged]),
        Err(Dav1dResult::from(Err::<(), _>(Rav1dError::InvalidArgument)))
    );
}

#[test]
fn dav1d_s_oss_fuzz_input_wraps_as_in_dav1d() {
    let frames = ivf_frames(OSS_FUZZ);
    assert!(!frames.is_empty());
    assert_eq!(
        decode(&frames),
        Err(Dav1dResult::from(Err::<(), _>(Rav1dError::InvalidArgument)))
    );
}
