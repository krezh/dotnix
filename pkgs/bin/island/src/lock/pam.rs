//! Asks PAM whether a password is right, as the service `island`.

use std::{
    ffi::{CStr, CString, c_char, c_int, c_void},
    path::Path,
    ptr,
};

use tracing::{debug, warn};

use super::{
    auth::{Authenticator, Verdict},
    password::Password,
};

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
    talk: extern "C" fn(c_int, *mut *const Message, *mut *mut Response, *mut c_void) -> c_int,
    data: *mut c_void,
}

#[repr(C)]
struct Handle {
    _private: [u8; 0],
}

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

/// Answers every hidden prompt with the password, and notes down what the modules say.
extern "C" fn talk(
    count: c_int,
    messages: *mut *const Message,
    responses: *mut *mut Response,
    data: *mut c_void,
) -> c_int {
    if !(1..=MAX_NUM_MSG).contains(&count) || messages.is_null() || responses.is_null() {
        return CONV_ERR;
    }
    // PAM hands back the pointer it was started with, which outlives the call.
    let talk = unsafe { &mut *data.cast::<Talk<'_>>() };
    // PAM frees the answers, so they come from C's allocator; zeroed, each starts as no answer.
    let answers: *mut Response =
        unsafe { libc::calloc(count as usize, size_of::<Response>()) }.cast();
    if answers.is_null() {
        return BUF_ERR;
    }
    for index in 0..count as usize {
        // PAM gives `count` messages.
        let message = unsafe { &**messages.add(index) };
        match message.style {
            PROMPT_ECHO_OFF => {
                let bytes = talk.password.bytes();
                // A byte more than the password, so it ends in a zero.
                unsafe {
                    let text: *mut c_char = libc::calloc(bytes.len() + 1, 1).cast();
                    if !text.is_null() {
                        ptr::copy_nonoverlapping(bytes.as_ptr().cast(), text, bytes.len());
                    }
                    (*answers.add(index)).text = text;
                }
            }
            ERROR_MSG | TEXT_INFO if !message.text.is_null() => {
                let text = unsafe { CStr::from_ptr(message.text) };
                talk.said.push(text.to_string_lossy().trim().to_owned());
            }
            _ => {}
        }
    }
    unsafe { *responses = answers };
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
        // Points into libc's own memory, copied before anything else asks.
        let user = unsafe {
            let entry = libc::getpwuid(libc::getuid());
            if entry.is_null() {
                return Err("cannot tell who is logged in".to_owned());
            }
            CStr::from_ptr((*entry).pw_name).to_owned()
        };
        Ok(Self { user })
    }
}

impl Authenticator for Pam {
    fn check(&mut self, password: &Password) -> Verdict {
        let mut talking = Talk {
            password,
            said: Vec::new(),
        };
        let conversation = Conversation {
            talk,
            data: (&raw mut talking).cast(),
        };
        let mut handle = ptr::null_mut();
        // Everything handed over outlives `pam_end`.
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
                pam_setcred(handle, REINITIALIZE_CRED);
            }
            let reason = pam_strerror(handle, status);
            let reason = if reason.is_null() {
                String::new()
            } else {
                CStr::from_ptr(reason).to_string_lossy().into_owned()
            };
            pam_end(handle, status);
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
