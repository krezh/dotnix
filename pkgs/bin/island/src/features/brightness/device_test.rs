#![forbid(unsafe_code)]

use super::{
    Connector, I2C_M_RD, I2cMsg, connector_for, connector_name, is_plugged, model_name,
    transfer_succeeded,
};

fn connector(name: &str, edid: Vec<u8>, adapter: Option<&str>) -> Connector {
    Connector {
        name: name.to_owned(),
        edid,
        adapter: adapter.map(str::to_owned),
    }
}

#[test]
fn a_connector_is_named_without_its_card() {
    assert_eq!(connector_name("card1-DP-1").as_deref(), Some("DP-1"));
    assert_eq!(connector_name("card0-eDP-1").as_deref(), Some("eDP-1"));
    assert_eq!(connector_name("card1"), None);
    assert_eq!(connector_name("renderD128"), None);
}

#[test]
fn a_monitor_is_found_by_its_edid_base_block() {
    let first = vec![1; 128];
    let mut second = vec![2; 384];
    let connectors = vec![
        connector("DP-1", first, None),
        connector("DP-2", second.clone(), None),
    ];
    second.truncate(128);
    let find = |edid: &[u8]| connector_for(&connectors, "i2c-9", edid, &[]);
    assert_eq!(find(&second).as_deref(), Some("DP-2"));
    assert_eq!(find(&[3; 128]), None);
    assert_eq!(find(&[2; 16]), None);
}

#[test]
fn identical_monitors_get_their_own_connectors() {
    let same = vec![1; 128];
    let unlinked = vec![
        connector("DP-1", same.clone(), None),
        connector("DP-2", same.clone(), None),
    ];
    let first = connector_for(&unlinked, "i2c-5", &same, &[]).unwrap();
    let second = connector_for(&unlinked, "i2c-6", &same, std::slice::from_ref(&first));
    assert_eq!(first, "DP-1");
    assert_eq!(second.as_deref(), Some("DP-2"));

    let linked = vec![
        connector("DP-1", same.clone(), Some("i2c-5")),
        connector("DP-2", same.clone(), Some("i2c-6")),
    ];
    assert_eq!(
        connector_for(&linked, "i2c-6", &same, &[]).as_deref(),
        Some("DP-2")
    );
}

#[test]
fn the_model_name_comes_from_its_edid_descriptor() {
    let mut edid = vec![0xAA; 256];
    edid[72..90].copy_from_slice(&[
        0, 0, 0, 0xFF, 0, b'H', b'S', b'3', b'P', b'7', b'0', b'1', b'1', b'0', b'5', b'\n', b' ',
        b' ',
    ]);
    edid[90..108].copy_from_slice(&[
        0, 0, 0, 0xFC, 0, b'S', b'y', b'n', b'c', b'M', b'a', b's', b't', b'e', b'r', b'\n', b' ',
        b' ',
    ]);
    assert_eq!(model_name(&edid).as_deref(), Some("SyncMaster"));
    edid[93] = 0xFE;
    assert_eq!(model_name(&edid), None);
    assert_eq!(model_name(&[0; 64]), None);
}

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

#[test]
fn a_monitor_asleep_is_still_plugged_in() {
    let connectors = vec![
        connector("DP-1", Vec::new(), None),
        connector("DP-2", vec![0; 128], None),
    ];
    assert!(is_plugged(&connectors, "DP-1", "DELL U2723QE"));
    assert!(is_plugged(&connectors, "DP-2", ""));
    assert!(!is_plugged(&connectors, "DP-2", "DELL U2723QE"));
    assert!(!is_plugged(&connectors, "DP-3", ""));
}
