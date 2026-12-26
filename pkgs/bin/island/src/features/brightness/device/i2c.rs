use std::{fs, marker::PhantomData, os::unix::io::AsRawFd};
const I2C_RDWR: libc::Ioctl = 0x0707;
const I2C_M_RD: u16 = 0x0001;

#[repr(C)]
pub(super) struct I2cMsg<'a> {
    addr: u16,
    flags: u16,
    len: u16,
    buf: *mut u8,
    _borrow: PhantomData<&'a mut [u8]>,
}

impl<'a> I2cMsg<'a> {
    pub(super) fn write(addr: u16, bytes: &'a mut [u8]) -> Option<Self> {
        Some(Self {
            addr,
            flags: 0,
            len: u16::try_from(bytes.len()).ok()?,
            buf: bytes.as_mut_ptr(),
            _borrow: PhantomData,
        })
    }

    pub(super) fn read(addr: u16, bytes: &'a mut [u8]) -> Option<Self> {
        Some(Self {
            flags: I2C_M_RD,
            ..Self::write(addr, bytes)?
        })
    }
}

#[repr(C)]
struct I2cRdwrIoctlData<'a> {
    msgs: *mut I2cMsg<'a>,
    nmsgs: u32,
}

fn transfer_succeeded(result: libc::c_int, expected: libc::c_int) -> Option<()> {
    (result == expected).then_some(())
}

pub(super) fn transfer<const N: usize>(file: &fs::File, mut msgs: [I2cMsg<'_>; N]) -> Option<()> {
    const { assert!(N > 0 && N <= 42, "I2C_RDWR_IOCTL_MAX_MSGS") };
    let mut data = I2cRdwrIoctlData {
        msgs: msgs.as_mut_ptr(),
        nmsgs: N as u32,
    };
    // Each message keeps its entire buffer exclusively borrowed until the ioctl returns.
    #[expect(unsafe_code)]
    let result = unsafe { libc::ioctl(file.as_raw_fd(), I2C_RDWR, &raw mut data) };
    transfer_succeeded(result, N as libc::c_int)
}

#[cfg(test)]
#[path = "i2c_test.rs"]
mod tests;
