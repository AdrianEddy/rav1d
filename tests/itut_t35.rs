//! Regression test: ITU-T T.35 metadata whose payload is too short for its trailing
//! bits and country code.
//!
//! `payload_size` in the `ObuMetaType::ItutT35` arm of `parse_obus` was a `usize`
//! where dav1d's is a `ptrdiff_t`, so the decrements wrapped instead of going below
//! zero for the `payload_size <= 0` check to refuse: a panic with overflow checks,
//! and in release a wrapped size whose read of the byte before the cursor, when it
//! was `0x80`, led `GetBits::get_bytes` to panic (fixed in 9d78516f, 1.1.1).
//!
//! Each input is one metadata OBU without a size field, of type 4 (ITU-T T.35):
//! the decoder logs it as malformed and goes on, and as it holds no frame, there is
//! no picture.

#![cfg(feature = "rust_api")]

use rav1d::{Decoder, Rav1dError, Settings};

/// `(what, OBU)`.
const SHORT_PAYLOADS: [(&str, &[u8]); 4] = [
    // The payload is the country code alone; in release, the byte read before the
    // cursor is `0x80`.
    ("country code 0x80 alone", &[0x28, 0x04, 0x80]),
    // Country code `0xFF` and its extension byte, `0x80`, alone.
    (
        "country code 0xFF and extension 0x80 alone",
        &[0x28, 0x04, 0xFF, 0x80],
    ),
    // A payload of one zero byte, all trailing bits.
    ("one zero byte", &[0x28, 0x04, 0x00]),
    // With an OBU extension header (`0xD9`): the country code `0x8C` alone.
    (
        "extension header, country code 0x8C alone",
        &[0x2D, 0xD9, 0x04, 0x8C],
    ),
];

#[test]
fn a_t35_payload_too_short_for_its_country_code_is_malformed() {
    for (what, obu) in SHORT_PAYLOADS {
        let mut settings = Settings::new();
        settings.set_n_threads(1);
        settings.set_max_frame_delay(1);
        let mut decoder = Decoder::with_settings(&settings).unwrap();
        assert_eq!(
            decoder.send_data(obu.into(), None, None, None),
            Ok(()),
            "{what}"
        );
        assert!(
            matches!(decoder.get_picture(), Err(Rav1dError::TryAgain)),
            "{what}"
        );
    }
}
