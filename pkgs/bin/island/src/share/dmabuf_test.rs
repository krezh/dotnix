use std::rc::Rc;

use super::Offer;

#[test]
fn stale_params_created_and_failed_do_not_corrupt_replacement_offer() {
    let size = (1920, 1080);
    let mut pending = Some(Offer {
        params: 2,
        shared: size,
    });
    let old = Rc::new("old");
    let held = Rc::downgrade(&old);
    assert!(Offer::resolve(&mut pending, &1, Ok(old), Some(size), |s| *s).is_none());
    assert!(held.upgrade().is_none());
    assert!(Offer::resolve(&mut pending, &1, Err::<(), _>(()), Some(size), |s| *s).is_none());
    let created = Offer::resolve(&mut pending, &2, Ok("new"), Some(size), |s| *s);
    assert_eq!(created, Some(Ok((size, "new"))));
    assert!(pending.is_none());
}

#[test]
fn a_resized_offer_drops_the_created_buffer() {
    let mut pending = Some(Offer {
        params: 1,
        shared: (800, 600),
    });
    let old = Rc::new("old");
    let held = Rc::downgrade(&old);
    let created = Offer::resolve(&mut pending, &1, Ok(old), Some((1920, 1080)), |s| *s);
    assert!(created.is_none());
    assert!(held.upgrade().is_none());
    assert!(pending.is_none());
}
