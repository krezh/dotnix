use super::wanted;

fn message(fields: &[&str]) -> Vec<u8> {
    fields
        .iter()
        .flat_map(|field| field.bytes().chain([0]))
        .collect()
}

#[test]
fn a_drive_plugged_in_is_heard() {
    let event = message(&[
        "add@/devices/pci0000:00/usb1/1-1/host0/target0:0:0/0:0:0:0/block/sda",
        "ACTION=add",
        "SUBSYSTEM=block",
        "DEVNAME=sda",
    ]);
    assert_eq!(wanted(&event), Some(()));
}

#[test]
fn other_devices_and_changes_are_not() {
    let backlight = message(&["change@/x", "ACTION=change", "SUBSYSTEM=backlight"]);
    let usb = message(&["add@/x", "ACTION=add", "SUBSYSTEM=usb"]);
    let hotplug = message(&["change@/x", "ACTION=change", "SUBSYSTEM=drm", "HOTPLUG=1"]);
    assert_eq!(wanted(&backlight), None);
    assert_eq!(wanted(&usb), None);
    assert_eq!(wanted(&hotplug), None);
}
