use std::{cell::RefCell, rc::Rc};

use super::{Targets, Window};

struct Mark {
    label: &'static str,
    log: Rc<RefCell<Vec<&'static str>>>,
}

impl Mark {
    fn new(label: &'static str, log: &Rc<RefCell<Vec<&'static str>>>) -> Self {
        Self {
            label,
            log: Rc::clone(log),
        }
    }
}

impl Drop for Mark {
    fn drop(&mut self) {
        self.log.borrow_mut().push(self.label);
    }
}

fn position(log: &[&'static str], label: &'static str) -> usize {
    log.iter()
        .position(|entry| *entry == label)
        .expect("label recorded")
}

#[test]
fn bound_drops_gpu_surface_before_native_owner() {
    let log = Rc::new(RefCell::new(Vec::new()));
    let mut bound = Window::new(Mark::new("native", &log));
    bound
        .init_window::<()>(|_| Ok(Mark::new("gpu", &log)))
        .expect("init");
    drop(bound);
    assert_eq!(*log.borrow(), ["gpu", "native"]);
}

#[test]
fn a_lost_drawing_can_be_rebound_after_an_unsuccessful_attempt() {
    let log = Rc::new(RefCell::new(Vec::new()));
    let mut window = Window::new(Mark::new("native", &log));
    window
        .init_window::<()>(|_| Ok(Mark::new("lost", &log)))
        .unwrap();
    window.clear_window();
    assert!(window.init_window(|_| Err("unavailable")).is_err());
    assert_eq!(*log.borrow(), ["lost"]);
    window
        .init_window::<()>(|_| Ok(Mark::new("replacement", &log)))
        .unwrap();
    window
        .init_window::<()>(|_| panic!("drawing already bound"))
        .unwrap();
    drop(window);
    assert_eq!(*log.borrow(), ["lost", "replacement", "native"]);
}

#[test]
fn targets_drop_each_gpu_surface_before_its_native_owner_before_and_after_hand_over() {
    for hand_over in [false, true] {
        let log = Rc::new(RefCell::new(Vec::new()));
        let mut lock = Window::new(Mark::new("lock_native", &log));
        lock.init_window::<()>(|_| Ok(Mark::new("lock_gpu", &log)))
            .expect("lock gpu");

        let mut overlay = Window::new(Mark::new("overlay_native", &log));
        overlay
            .init_window::<()>(|_| Ok(Mark::new("overlay_gpu", &log)))
            .expect("overlay gpu");

        let mut targets = Targets::new(lock);
        targets.set_overlay(overlay);
        if hand_over {
            assert!(targets.hand_over());
            targets.close_overlay(|_| true);
            assert!(targets.overlay.is_some());
        }
        drop(targets);

        let events = log.borrow();
        assert!(position(&events, "lock_gpu") < position(&events, "lock_native"));
        assert!(position(&events, "overlay_gpu") < position(&events, "overlay_native"));
    }
}

#[test]
fn closing_overlay_before_hand_over_drops_overlay_gpu_before_overlay_native() {
    let log = Rc::new(RefCell::new(Vec::new()));
    let mut lock = Window::new(Mark::new("lock_native", &log));
    lock.init_window::<()>(|_| Ok(Mark::new("lock_gpu", &log)))
        .expect("lock gpu");

    let mut overlay = Window::new(Mark::new("overlay_native", &log));
    overlay
        .init_window::<()>(|_| Ok(Mark::new("overlay_gpu", &log)))
        .expect("overlay gpu");

    let mut targets = Targets::new(lock);
    targets.set_overlay(overlay);
    targets.close_overlay(|_| true);
    assert!(targets.overlay.is_none());
    assert_eq!(*log.borrow(), ["overlay_gpu", "overlay_native"]);

    drop(targets);
    assert_eq!(
        *log.borrow(),
        ["overlay_gpu", "overlay_native", "lock_gpu", "lock_native"]
    );
}
