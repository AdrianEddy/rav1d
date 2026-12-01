//! rav1d's `extern "C-unwind"` API: a panic inside a call unwinds out of it to the
//! caller, where `extern "C"` would abort the process at the boundary.
//!
//! The panic here is the caller's own picture allocator's, which rav1d calls from
//! inside `dav1d_send_data` when it decodes a frame with one frame context: it unwinds
//! through rav1d's frame decode and out of `dav1d_send_data` into `catch_unwind`.
//! A Rust caller of the C API can then contain any panic of rav1d's in the same way.
//! After such a panic, the context and the data are never released: rav1d broke off
//! mid-call, and `dav1d_send_data` had moved the data's reference into a value the
//! unwind dropped, so `dav1d_data_unref` would release it a second time.
//!
//! The input is a 64x48 8-bit 4:2:0 still: one temporal unit of a temporal
//! delimiter, a sequence header and a frame.

use std::ffi::c_void;
use std::mem::MaybeUninit;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::ptr::{self, NonNull};

use rav1d::include::dav1d::data::Dav1dData;
use rav1d::include::dav1d::dav1d::{Dav1dContext, Dav1dLogger, Dav1dSettings};
use rav1d::include::dav1d::picture::{Dav1dPicAllocator, Dav1dPicture};
use rav1d::send_sync_non_null::SendSyncNonNull;
use rav1d::{dav1d_data_create, dav1d_default_settings, dav1d_open, dav1d_send_data, Dav1dResult};

const STILL: &[u8] = include_bytes!("data/still_64x48.obu");

const PANIC: &str = "the picture allocator panics";

unsafe extern "C-unwind" fn alloc_panics(
    _pic: *mut Dav1dPicture,
    _cookie: Option<SendSyncNonNull<c_void>>,
) -> Dav1dResult {
    panic!("{PANIC}");
}

unsafe extern "C-unwind" fn release_nothing(
    _pic: *mut Dav1dPicture,
    _cookie: Option<SendSyncNonNull<c_void>>,
) {
}

#[test]
fn a_panic_inside_dav1d_send_data_unwinds_to_the_caller() {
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
    settings.allocator = Dav1dPicAllocator {
        cookie: None,
        alloc_picture_callback: Some(alloc_panics),
        release_picture_callback: Some(release_nothing),
    };
    let mut context = None::<Dav1dContext>;
    // SAFETY: both pointers are to live locals.
    let opened = unsafe {
        dav1d_open(
            Some(NonNull::from(&mut context)),
            Some(NonNull::from(&mut settings)),
        )
    };
    assert_eq!(opened, Dav1dResult(0));
    let context = context.unwrap();

    let mut data = Dav1dData::default();
    // SAFETY: `data` is a live, default `Dav1dData`.
    let buffer = unsafe { dav1d_data_create(Some(NonNull::from(&mut data)), STILL.len()) };
    assert!(!buffer.is_null());
    // SAFETY: `buffer` holds `STILL.len()` writable bytes, apart from `STILL`.
    unsafe { ptr::copy_nonoverlapping(STILL.as_ptr(), buffer, STILL.len()) };

    let sent = catch_unwind(AssertUnwindSafe(|| {
        // SAFETY: `context` is open, `data` is live.
        unsafe { dav1d_send_data(Some(context), Some(NonNull::from(&mut data))) }
    }));
    let payload = sent.expect_err("the allocator's panic unwinds out of `dav1d_send_data`");
    assert_eq!(
        payload.downcast_ref::<String>().map(String::as_str),
        Some(PANIC)
    );
    // The context and the data are leaked, never released (module docs).
}
