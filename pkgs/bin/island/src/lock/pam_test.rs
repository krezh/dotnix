use std::{
    cell::RefCell,
    ffi::{CStr, c_int, c_void},
    ptr, slice,
};

use super::{
    Answers, BUF_ERR, CONV_ERR, ERROR_MSG, MAX_NUM_MSG, Message, PROMPT_ECHO_OFF, Response,
    SUCCESS, TEXT_INFO, Talk, talk,
};
use crate::lock::password::Password;

const PROMPT_ECHO_ON: c_int = 2;

#[derive(Default)]
struct Allocations {
    fail_on: usize,
    calls: usize,
    live: Vec<(*mut c_void, usize, bool)>,
    freed_texts: Vec<(usize, bool)>,
    reserved_at_failure: Vec<(usize, bool)>,
}

impl Allocations {
    // Only inspect live text buffers between writes, never response array padding.
    fn text_state(&self, index: usize) -> Option<(usize, bool)> {
        let (ptr, len, is_text) = self.live[index];
        if !is_text {
            return None;
        }
        #[expect(unsafe_code)]
        let bytes = unsafe { slice::from_raw_parts(ptr.cast::<u8>(), len) };
        Some((len, bytes.iter().all(|&b| b == 0)))
    }
}

thread_local! {
    static ALLOCATIONS: RefCell<Allocations> = RefCell::default();
}

// Keep the libc ownership contract, but allow a specific allocation to fail.
#[expect(
    unsafe_code,
    reason = "track the real libc allocation for failure injection"
)]
pub(super) unsafe fn calloc(count: usize, size: usize) -> *mut c_void {
    ALLOCATIONS.with_borrow_mut(|state| {
        state.calls += 1;
        if state.calls == state.fail_on {
            // Observe the earlier replies before rollback can wipe an early password copy.
            state.reserved_at_failure = (0..state.live.len())
                .filter_map(|index| state.text_state(index))
                .collect();
            return ptr::null_mut();
        }
        let ptr = unsafe { libc::calloc(count, size) };
        if !ptr.is_null() {
            // Prompt buffers use byte-sized elements; the array uses size_of::<Response>().
            state.live.push((ptr, count * size, size == 1));
        }
        ptr
    })
}

#[expect(
    unsafe_code,
    reason = "inspect the live allocation immediately before free"
)]
pub(super) unsafe fn free(ptr: *mut c_void) {
    ALLOCATIONS.with_borrow_mut(|state| {
        let index = state
            .live
            .iter()
            .position(|&(base, ..)| base == ptr)
            .unwrap();
        if let Some(text) = state.text_state(index) {
            state.freed_texts.push(text);
        }
        state.live.swap_remove(index);
    });
    unsafe { libc::free(ptr) };
}

fn password(text: &str) -> Password {
    let mut pw = Password::new().unwrap();
    assert!(pw.push(text));
    pw
}

#[test]
fn pam_never_checks_only_a_password_prefix() {
    for invalid in ["\0secret", "sec\0ret", "secret\0"] {
        assert!(Talk::new(&password(invalid)).is_none());
    }
}

#[test]
fn talk_rejects_null_pointers_and_bad_counts() {
    let pw = password("secret");
    let mut talking = Talk::new(&pw).unwrap();
    let msg = Message {
        style: PROMPT_ECHO_OFF,
        text: ptr::null(),
    };
    let messages = [Some(&msg)];
    let mut responses = ptr::null_mut();
    let data = (&raw mut talking).cast();
    // These arguments must be rejected before dereferencing any input or output.
    #[expect(unsafe_code)]
    unsafe {
        assert_eq!(
            talk(0, messages.as_ptr(), &raw mut responses, data),
            CONV_ERR
        );
        assert_eq!(
            talk(MAX_NUM_MSG + 1, messages.as_ptr(), &raw mut responses, data),
            CONV_ERR
        );
        assert_eq!(talk(1, ptr::null(), &raw mut responses, data), CONV_ERR);
        assert_eq!(talk(1, messages.as_ptr(), ptr::null_mut(), data), CONV_ERR);
        assert_eq!(
            talk(1, messages.as_ptr(), &raw mut responses, ptr::null_mut()),
            CONV_ERR
        );
    }
    assert!(responses.is_null());
}

fn rejected(styles: &[Option<c_int>], fail_on: usize, status: c_int) {
    let pw = password("secret");
    let mut talking = Talk::new(&pw).unwrap();
    let inputs: Vec<_> = styles
        .iter()
        .map(|style| {
            style.map(|style| Message {
                style,
                text: ptr::null(),
            })
        })
        .collect();
    let messages: Vec<_> = inputs.iter().map(Option::as_ref).collect();
    let mut responses = ptr::null_mut();
    ALLOCATIONS.set(Allocations {
        fail_on,
        ..Allocations::default()
    });
    // The nullable pointers and the output slot outlive this synchronous callback.
    #[expect(unsafe_code)]
    let actual = unsafe {
        talk(
            messages.len() as c_int,
            messages.as_ptr(),
            &raw mut responses,
            (&raw mut talking).cast(),
        )
    };
    assert_eq!(actual, status);
    assert!(responses.is_null());
    ALLOCATIONS.with_borrow(|state| {
        assert!(state.live.is_empty());
        assert_eq!(state.calls, fail_on);
        let reserved = vec![(pw.bytes().len() + 1, true); fail_on.saturating_sub(2)];
        assert_eq!(state.reserved_at_failure, reserved);
        assert_eq!(state.freed_texts, reserved);
    });
}

#[test]
fn talk_rejects_null_message_before_allocating_replies() {
    rejected(&[Some(PROMPT_ECHO_OFF), None], 0, CONV_ERR);
}

#[test]
fn talk_rejects_unsupported_prompt_before_allocating_replies() {
    rejected(&[Some(PROMPT_ECHO_OFF), Some(PROMPT_ECHO_ON)], 0, CONV_ERR);
}

#[test]
fn talk_returns_buf_err_without_copying_any_password_on_calloc_failure() {
    let messages = [
        Some(PROMPT_ECHO_OFF),
        Some(TEXT_INFO),
        Some(PROMPT_ECHO_OFF),
        Some(PROMPT_ECHO_OFF),
    ];
    for fail_on in 1..=4 {
        rejected(&messages, fail_on, BUF_ERR);
    }
}

#[test]
fn dropping_populated_answers_wipes_even_bytes_after_a_nul() {
    // Bypass Talk's NUL rejection to exercise the guard independently of the callback.
    let pw = password("\0secret");
    let prompt = Message {
        style: PROMPT_ECHO_OFF,
        text: ptr::null(),
    };
    let len = pw.bytes().len();
    ALLOCATIONS.set(Allocations::default());
    let mut answers = Answers::reserve(&[Some(&prompt), Some(&prompt)], len).unwrap();
    answers.fill(&pw);
    ALLOCATIONS.with_borrow(|state| {
        assert_eq!(state.text_state(1), Some((len + 1, false)));
        assert_eq!(state.text_state(2), Some((len + 1, false)));
    });
    drop(answers);
    ALLOCATIONS.with_borrow(|state| {
        assert!(state.live.is_empty());
        assert_eq!(state.freed_texts, [(len + 1, true); 2]);
    });
}

fn check_answers(text: &str, with_prompts: bool) {
    let pw = password(text);
    let mut talking = Talk::new(&pw).unwrap();
    let prompt = Message {
        style: PROMPT_ECHO_OFF,
        text: c"Password:".as_ptr(),
    };
    let info = Message {
        style: TEXT_INFO,
        text: c"  Account notice  ".as_ptr(),
    };
    let empty_err = Message {
        style: ERROR_MSG,
        text: ptr::null(),
    };
    let batch = [Some(&prompt), Some(&info), Some(&empty_err), Some(&prompt)];
    let messages = if with_prompts {
        &batch[..]
    } else {
        &batch[1..3]
    };
    let mut responses: *mut Response = ptr::null_mut();
    ALLOCATIONS.set(Allocations::default());
    // On success the caller owns the response array and each individual string.
    #[expect(unsafe_code)]
    let status = unsafe {
        talk(
            messages.len() as c_int,
            messages.as_ptr(),
            &raw mut responses,
            (&raw mut talking).cast(),
        )
    };
    assert_eq!(status, SUCCESS);
    assert!(!responses.is_null());
    assert_eq!(talking.said, ["Account notice"]);
    #[expect(unsafe_code)]
    unsafe {
        let rows = slice::from_raw_parts(responses, messages.len());
        assert!(rows.iter().all(|row| row.code == 0));
        if with_prompts {
            assert_ne!(rows[0].text, rows[3].text);
        }
        for (row, message) in rows.iter().zip(messages) {
            if message.unwrap().style == PROMPT_ECHO_OFF {
                assert!(!row.text.is_null());
                assert_eq!(CStr::from_ptr(row.text).to_bytes(), text.as_bytes());
                free(row.text.cast());
            } else {
                assert!(row.text.is_null());
            }
        }
        free(responses.cast());
    }
    ALLOCATIONS.with_borrow(|state| {
        assert!(state.live.is_empty());
        assert_eq!(state.calls, if with_prompts { 3 } else { 1 });
    });
}

#[test]
fn talk_answers_hidden_prompts_and_collects_info_and_error_messages() {
    check_answers("hunter2", true);
}

#[test]
fn empty_password_still_gets_separate_terminated_answers() {
    check_answers("", true);
}

#[test]
fn notices_only_need_the_response_array() {
    check_answers("unused", false);
}
