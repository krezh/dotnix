//! Asks PAM whether a password is right, as the service `island`.

use std::{
    ffi::{CStr, CString, c_char, c_int, c_void},
    path::Path,
    ptr::{self, NonNull},
    slice,
};

#[cfg(not(test))]
use libc::{calloc, free};
#[cfg(test)]
use tests::{calloc, free};
use tracing::{debug, warn};
use zeroize::Zeroize;

use super::{
    auth::{Authenticator, Verdict},
    password::Password,
};
use crate::user;

const SERVICE: &CStr = c"island";
const SERVICE_FILE: &str = "/etc/pam.d/island";

const SUCCESS: c_int = 0;
const BUF_ERR: c_int = 5;
const AUTH_ERR: c_int = 7;
const USER_UNKNOWN: c_int = 10;
const MAXTRIES: c_int = 11;
const CONV_ERR: c_int = 19;
const REINITIALIZE_CRED: c_int = 0x0008;
const PROMPT_ECHO_OFF: c_int = 1;
const ERROR_MSG: c_int = 3;
const TEXT_INFO: c_int = 4;
const MAX_NUM_MSG: c_int = 32;

#[repr(C)]
struct Message {
    style: c_int,
    text: *const c_char,
}

#[repr(C)]
struct Response {
    text: *mut c_char,
    code: c_int,
}

#[repr(C)]
struct Conversation {
    talk: unsafe extern "C" fn(
        c_int,
        *const Option<&Message>,
        *mut *mut Response,
        *mut c_void,
    ) -> c_int,
    data: *mut c_void,
}

#[repr(C)]
struct Handle {
    _private: [u8; 0],
}

#[expect(unsafe_code, reason = "Linux-PAM application ABI")]
#[link(name = "pam")]
unsafe extern "C" {
    fn pam_start(
        service: *const c_char,
        user: *const c_char,
        conversation: *const Conversation,
        handle: *mut *mut Handle,
    ) -> c_int;
    fn pam_authenticate(handle: *mut Handle, flags: c_int) -> c_int;
    fn pam_setcred(handle: *mut Handle, flags: c_int) -> c_int;
    fn pam_end(handle: *mut Handle, status: c_int) -> c_int;
    fn pam_strerror(handle: *mut Handle, status: c_int) -> *const c_char;
}

/// What the conversation answers with, and what it was told.
struct Talk<'a> {
    password: &'a Password,
    said: Vec<String>,
}

impl<'a> Talk<'a> {
    fn new(password: &'a Password) -> Option<Self> {
        // PAM reads a C string. Never authenticate just the prefix before a NUL.
        if password.bytes().contains(&0) {
            return None;
        }
        Some(Self {
            password,
            said: Vec::new(),
        })
    }
}

/// Owns the response array and each separately allocated prompt until PAM takes both.
struct Answers {
    rows: NonNull<[Response]>,
    len: usize,
}

impl Answers {
    fn reserve(messages: &[Option<&Message>], len: usize) -> Option<Self> {
        let size = len.checked_add(1)?;
        // All-zero Response is a null text pointer and a zero return code.
        #[expect(unsafe_code)]
        let base = unsafe { calloc(messages.len(), size_of::<Response>()) };
        let rows = NonNull::slice_from_raw_parts(NonNull::new(base.cast())?, messages.len());
        let mut answers = Self { rows, len };
        // The guard owns the array even if a later allocation fails.
        #[expect(unsafe_code)]
        let rows = unsafe { answers.rows.as_mut() };
        for (row, message) in rows.iter_mut().zip(messages) {
            if message.is_some_and(|m| m.style == PROMPT_ECHO_OFF) {
                #[expect(unsafe_code)]
                let text = unsafe { calloc(size, 1) };
                row.text = NonNull::new(text)?.as_ptr().cast();
            }
        }
        Some(answers)
    }

    fn fill(&mut self, password: &Password) {
        let bytes = password.bytes();
        // Each non-null slot owns len + 1 zeroed bytes. Leave the trailing NUL intact.
        #[expect(unsafe_code)]
        unsafe {
            for row in self.rows.as_mut() {
                if !row.text.is_null() {
                    slice::from_raw_parts_mut(row.text.cast::<u8>(), self.len)
                        .copy_from_slice(bytes);
                }
            }
        }
    }

    fn into_raw(mut self, password: &Password) -> *mut Response {
        // No validation, allocation or notice handling may follow the first secret copy.
        self.fill(password);
        let base = self.rows.as_ptr().cast();
        std::mem::forget(self);
        base
    }
}

impl Drop for Answers {
    fn drop(&mut self) {
        // No pointer has escaped. Use the original length even for embedded NULs.
        #[expect(unsafe_code)]
        unsafe {
            for row in self.rows.as_mut() {
                if !row.text.is_null() {
                    slice::from_raw_parts_mut(row.text.cast::<u8>(), self.len).zeroize();
                    free(row.text.cast());
                }
            }
            free(self.rows.as_ptr().cast());
        }
    }
}

/// # Safety
/// PAM supplies `count` nullable message pointers, C strings for notices, a writable
/// result slot and exclusive access to the `Talk` passed to pam_start.
#[expect(
    unsafe_code,
    reason = "Linux-PAM message array, context and output slot"
)]
unsafe extern "C" fn talk(
    count: c_int,
    messages: *const Option<&Message>,
    responses: *mut *mut Response,
    data: *mut c_void,
) -> c_int {
    if !(1..=MAX_NUM_MSG).contains(&count)
        || messages.is_null()
        || responses.is_null()
        || data.is_null()
    {
        return CONV_ERR;
    }
    // Option<&Message> has the nullable pointer layout of Linux-PAM's message array.
    let messages = unsafe { slice::from_raw_parts(messages, count as usize) };
    let talk = unsafe { &mut *data.cast::<Talk<'_>>() };
    for &message in messages {
        let Some(message) = message else {
            return CONV_ERR;
        };
        match message.style {
            PROMPT_ECHO_OFF => {}
            ERROR_MSG | TEXT_INFO if !message.text.is_null() => {
                // Only notice strings are read, never the text of a hidden prompt.
                let text = unsafe { CStr::from_ptr(message.text) };
                talk.said.push(text.to_string_lossy().trim().to_owned());
            }
            ERROR_MSG | TEXT_INFO => {}
            _ => return CONV_ERR,
        }
    }
    let Some(answers) = Answers::reserve(messages, talk.password.bytes().len()) else {
        return BUF_ERR;
    };
    // PAM's output slot need not be initialized on entry.
    unsafe { responses.write(answers.into_raw(talk.password)) };
    SUCCESS
}

pub struct Pam {
    user: CString,
}

impl Pam {
    /// Refuses where a password could never be right, before anything is locked.
    pub fn new() -> Result<Self, String> {
        if !Path::new(SERVICE_FILE).exists() {
            return Err(format!(
                "{SERVICE_FILE} is missing, so no password would unlock the screen; \
                 set security.pam.services.island in the NixOS config"
            ));
        }
        let user = user::current_cstr().ok_or_else(|| "cannot tell who is logged in".to_owned())?;
        Ok(Self { user })
    }
}

impl Authenticator for Pam {
    fn check(&mut self, password: &Password) -> Verdict {
        let Some(mut talking) = Talk::new(password) else {
            return Verdict::Wrong;
        };
        let conversation = Conversation {
            talk,
            data: (&raw mut talking).cast(),
        };
        let mut handle = ptr::null_mut();
        // Everything handed over outlives `pam_end`.
        #[expect(unsafe_code)]
        let (status, reason) = unsafe {
            let started = pam_start(
                SERVICE.as_ptr(),
                self.user.as_ptr(),
                &raw const conversation,
                &raw mut handle,
            );
            if started != SUCCESS {
                return Verdict::Failed("Cannot check passwords".to_owned());
            }
            let status = pam_authenticate(handle, 0);
            if status == SUCCESS {
                let cred = pam_setcred(handle, REINITIALIZE_CRED);
                if cred != SUCCESS {
                    let cred_reason = pam_strerror(handle, cred);
                    let cred_reason = if cred_reason.is_null() {
                        String::new()
                    } else {
                        CStr::from_ptr(cred_reason).to_string_lossy().into_owned()
                    };
                    warn!(
                        status = cred,
                        "PAM could not refresh credentials: {cred_reason}"
                    );
                }
            }
            let mut reason = String::new();
            if status != SUCCESS {
                let message = pam_strerror(handle, status);
                if !message.is_null() {
                    reason = CStr::from_ptr(message).to_string_lossy().into_owned();
                }
            }
            let ended = pam_end(handle, status);
            if ended != SUCCESS {
                warn!(status = ended, "PAM could not end session");
            }
            (status, reason)
        };
        match status {
            SUCCESS => Verdict::Right,
            AUTH_ERR | USER_UNKNOWN | MAXTRIES => {
                debug!(reason, "PAM said no");
                // Such as an account locked after too many tries.
                match talking.said.into_iter().find(|said| !said.is_empty()) {
                    Some(said) => Verdict::Failed(said),
                    None => Verdict::Wrong,
                }
            }
            _ => {
                warn!(status, "PAM could not check the password: {reason}");
                Verdict::Failed(reason)
            }
        }
    }
}

#[cfg(test)]
#[path = "pam_test.rs"]
mod tests;
