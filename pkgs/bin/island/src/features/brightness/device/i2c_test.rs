#![forbid(unsafe_code)]

use super::{I2C_M_RD, I2cMsg, transfer_succeeded};

#[test]
fn i2c_transfer_result_requires_all_messages() {
    assert_eq!(transfer_succeeded(2, 2), Some(()));
    assert_eq!(transfer_succeeded(1, 1), Some(()));
    assert_eq!(transfer_succeeded(1, 2), None);
    assert_eq!(transfer_succeeded(0, 1), None);
    assert_eq!(transfer_succeeded(-1, 1), None);
    assert_eq!(transfer_succeeded(3, 2), None);
}

#[test]
fn i2c_messages_borrow_the_requested_buffers_and_reject_oversized_transfers() {
    let mut write_buf = [0x01u8, 0x02];
    let mut read_buf = [0u8; 4];
    let source = write_buf.as_mut_ptr();
    let destination = read_buf.as_mut_ptr();
    let msgs = [
        I2cMsg::write(0x50, &mut write_buf).unwrap(),
        I2cMsg::read(0x50, &mut read_buf).unwrap(),
    ];
    assert_eq!(msgs[0].buf, source);
    assert_eq!(msgs[1].buf, destination);
    assert_eq!(msgs[0].addr, 0x50);
    assert_eq!(msgs[0].flags, 0);
    assert_eq!(msgs[0].len, 2);
    assert_eq!(msgs[1].addr, 0x50);
    assert_eq!(msgs[1].flags, I2C_M_RD);
    assert_eq!(msgs[1].len, 4);

    let mut oversized = vec![0u8; usize::from(u16::MAX) + 1];
    assert!(I2cMsg::read(0x50, &mut oversized).is_none());
    assert!(I2cMsg::write(0x50, &mut oversized).is_none());
}
