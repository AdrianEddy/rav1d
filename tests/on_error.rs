//! Regression test: a frame whose decode fails, with a single frame context.
//!
//! With one frame context (`n_threads = 1` or `max_frame_delay = 1`),
//! `rav1d_submit_frame` decodes the frame inline. When `rav1d_decode_frame` fails,
//! `rav1d_decode_frame_exit` has already released the frame header, and the error path's
//! `on_error` then unwrapped it: "called `Option::unwrap()` on a `None` value", a panic in
//! release builds too, which aborts at the `extern "C"` API (fixed in 6c6f4637, 1.1.1).
//!
//! The input is a 64x48 8-bit 4:2:0 still (one temporal unit: a temporal delimiter,
//! a sequence header and a frame) whose sequence header's first byte, `seq_profile` in
//! its top three bits, was changed from `0x1F` to `0x5F` (profile 0 to 2):
//! the colour config then reads otherwise and the tile data no longer decodes.

#![cfg(feature = "rust_api")]

use rav1d::{Decoder, Rav1dError, Settings};

const DAMAGED_STILL: &[u8] = include_bytes!("data/on_error_damaged_still.obu");

/// The byte the damage changed: the sequence header's first.
const SEQ_PROFILE_AT: usize = 4;

/// A decoder with one frame context.
fn decoder() -> Decoder {
    let mut settings = Settings::new();
    settings.set_n_threads(1);
    settings.set_max_frame_delay(1);
    Decoder::with_settings(&settings).unwrap()
}

#[test]
fn the_undamaged_still_decodes() {
    let mut still = DAMAGED_STILL.to_vec();
    assert_eq!(still[SEQ_PROFILE_AT], 0x5F);
    still[SEQ_PROFILE_AT] = 0x1F;
    let mut decoder = decoder();
    decoder
        .send_data(still.into_boxed_slice(), None, None, None)
        .unwrap();
    let picture = decoder.get_picture().unwrap();
    assert_eq!((picture.width(), picture.height()), (64, 48));
}

#[test]
fn a_frame_that_fails_to_decode_with_one_frame_context_is_an_error() {
    let mut decoder = decoder();
    let sent = decoder.send_data(DAMAGED_STILL.into(), None, None, None);
    assert!(
        matches!(sent, Err(error) if error != Rav1dError::TryAgain),
        "the frame's decode error, not {sent:?}",
    );
    assert!(matches!(decoder.get_picture(), Err(Rav1dError::TryAgain)));
}
