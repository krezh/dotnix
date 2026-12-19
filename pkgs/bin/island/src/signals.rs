use std::{io, mem::MaybeUninit, ptr};

use rustix::process::Signal;

/// Undo an inherited SIG_IGN without changing the calling thread's signal mask.
pub fn restore_default(signal: Signal) -> io::Result<()> {
    // On Linux the all-zero action is SIG_DFL, no flags, no restorer and an empty mask.
    const _: () = assert!(libc::SIG_DFL == 0);
    let action = MaybeUninit::<libc::sigaction>::zeroed();
    // libc reads the action synchronously; no Rust handler or previous action escapes.
    #[expect(unsafe_code)]
    let result = unsafe { libc::sigaction(signal.as_raw(), action.as_ptr(), ptr::null_mut()) };
    if result != 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(())
}
