use std::{
    ffi::{CStr, CString},
    ptr,
};

const DEFAULT_BUF: usize = 1024;
const MAX_BUF: usize = 1024 * 1024;

fn name_in_buffer(buf: &[u8], name: *const libc::c_char) -> Option<&CStr> {
    let offset = name.addr().checked_sub(buf.as_ptr().addr())?;
    CStr::from_bytes_until_nul(buf.get(offset..)?).ok()
}

fn lookup_with_initial(uid: libc::uid_t, initial: usize) -> Option<CString> {
    let mut local = [0; DEFAULT_BUF];
    let mut large = Vec::new();
    let mut capacity = initial.clamp(1, MAX_BUF);
    loop {
        let buf = if capacity <= local.len() {
            &mut local[..capacity]
        } else {
            large.resize(capacity, 0);
            large.as_mut_slice()
        };
        let mut pwd = libc::passwd {
            pw_name: ptr::null_mut(),
            pw_passwd: ptr::null_mut(),
            pw_uid: 0,
            pw_gid: 0,
            pw_gecos: ptr::null_mut(),
            pw_dir: ptr::null_mut(),
            pw_shell: ptr::null_mut(),
        };
        let mut result = ptr::null_mut();
        // All outputs are distinct and writable. NSS stores strings in buf; never
        // dereference the returned pointers or search beyond that buffer for a NUL.
        #[expect(unsafe_code)]
        let status = unsafe {
            libc::getpwuid_r(
                uid,
                &raw mut pwd,
                buf.as_mut_ptr().cast(),
                buf.len(),
                &raw mut result,
            )
        };
        match status {
            0 if result == &raw mut pwd => {
                return name_in_buffer(buf, pwd.pw_name).map(CStr::to_owned);
            }
            libc::EINTR => continue,
            libc::ERANGE if capacity < MAX_BUF => capacity = (capacity * 2).min(MAX_BUF),
            _ => return None,
        }
    }
}

pub fn current_cstr() -> Option<CString> {
    let uid = rustix::process::getuid().as_raw();
    lookup_with_initial(uid, DEFAULT_BUF)
}

pub fn current() -> Option<String> {
    current_cstr().map(|name| {
        name.into_string()
            .unwrap_or_else(|error| error.into_cstring().to_string_lossy().into_owned())
    })
}

#[cfg(test)]
#[path = "user_test.rs"]
mod tests;
