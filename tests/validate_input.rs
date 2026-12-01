//! A failed input validation check (`validate_input!`) is the caller's bug. With
//! debug assertions rav1d panics there, where dav1d aborts, and the panic unwinds out
//! of the `extern "C-unwind"` API to the caller; without them, the call answers
//! `EINVAL`, as dav1d's does.
//!
//! The check here is `dav1d_parse_sequence_header`'s on the size of its data: 0.

use std::mem::MaybeUninit;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::ptr::NonNull;

use rav1d::include::dav1d::headers::Dav1dSequenceHeader;
use rav1d::{dav1d_parse_sequence_header, Dav1dResult, Rav1dError};

#[test]
fn a_failed_input_validation_check_panics_with_debug_assertions() {
    let mut header = MaybeUninit::<Dav1dSequenceHeader>::uninit();
    let parsed = catch_unwind(AssertUnwindSafe(|| {
        // SAFETY: `header` is a live local the call may write; the data pointer is
        // dangling, which is valid for the 0 bytes the call may read.
        unsafe {
            dav1d_parse_sequence_header(
                Some(NonNull::from(&mut header).cast()),
                Some(NonNull::dangling()),
                0,
            )
        }
    }));
    if cfg!(debug_assertions) {
        let payload = parsed.expect_err("a failed check panics with debug assertions");
        let message = payload.downcast_ref::<String>().map(String::as_str);
        assert!(
            message.is_some_and(|message| message.starts_with("Input validation check `")
                && message.contains("sz > 0 && sz <= usize::MAX / 2")
                && message.ends_with("` failed")),
            "{message:?}"
        );
    } else {
        assert_eq!(
            parsed.ok(),
            Some(Dav1dResult::from(Err::<(), _>(Rav1dError::InvalidArgument)))
        );
    }
}
