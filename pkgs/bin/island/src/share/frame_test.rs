use std::rc::Rc;

use wayland_client::WEnum;

use super::{Event, Update, dispatch};

#[test]
fn only_the_matching_ready_returns_the_buffer_once() {
    let mut pending = Some((2, "dma-buf"));
    let mut deliver = |id, event| dispatch(&mut pending, |p| p.0 == id, event, |p| p.1);
    assert!(deliver(1, Event::Ready).is_none());
    assert!(
        deliver(
            1,
            Event::Failed {
                reason: WEnum::Unknown(0)
            }
        )
        .is_none()
    );
    let damage = Event::Damage {
        x: 0,
        y: 0,
        width: 10,
        height: 10,
    };
    assert!(matches!(deliver(2, damage), Some(Update::Damage)));
    assert!(matches!(
        deliver(2, Event::Ready),
        Some(Update::Ready("dma-buf"))
    ));
    assert!(deliver(2, Event::Ready).is_none());
}

#[test]
fn failure_drops_the_mapping_without_making_it_readable() {
    let mapping = Rc::new(());
    let held = Rc::downgrade(&mapping);
    let mut pending = Some(mapping);
    let failed = Event::Failed {
        reason: WEnum::Unknown(0),
    };
    let result = dispatch(
        &mut pending,
        |_| true,
        failed,
        |_| panic!("read failed frame"),
    );
    assert!(matches!(result, Some(Update::Failed)));
    assert!(held.upgrade().is_none());
    assert!(dispatch(&mut pending, |_| true, Event::Ready, |p| p).is_none());
}

#[test]
fn presentation_time_does_not_finish_a_mapped_capture() {
    let mut pending = Some(7);
    let event = Event::PresentationTime {
        tv_sec_hi: 0,
        tv_sec_lo: 8,
        tv_nsec: 123,
    };
    let result = dispatch(&mut pending, |_| true, event, |value| value + 1);
    assert!(matches!(result, Some(Update::Presented(at)) if at.as_nanos() == 8_000_000_123));
    let result = dispatch(&mut pending, |_| true, Event::Ready, |value| value + 1);
    assert!(matches!(result, Some(Update::Ready(8))));
}
