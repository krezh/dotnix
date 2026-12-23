use taffy::prelude::TaffyMaxContent;

use super::*;

fn layout(node: &Node) -> (TaffyTree<Context>, Laid) {
    let mut taffy: TaffyTree<Context> = TaffyTree::new();
    let laid = tree(node, Words::base(1.0), &mut taffy);
    taffy
        .compute_layout_with_measure(laid.id, Size::MAX_CONTENT, |inputs, _, _, style| {
            compute_leaf_layout(inputs, style, |_, _| 0.0, |_, _| Size::ZERO)
        })
        .unwrap();
    (taffy, laid)
}

fn compute(taffy: &mut TaffyTree<Context>, root: NodeId) {
    taffy
        .compute_layout_with_measure(root, Size::MAX_CONTENT, |inputs, _, context, style| {
            compute_leaf_layout(
                inputs,
                style,
                |_, _| 0.0,
                |_, _| match context.as_deref() {
                    Some(context) => Size {
                        width: context.text.len() as f32 * 7.0,
                        height: 10.0,
                    },
                    None => Size::ZERO,
                },
            )
        })
        .unwrap();
}

fn rects(taffy: &TaffyTree<Context>, laid: &Laid, out: &mut Vec<[f32; 4]>) {
    out.push(rect(taffy, laid));
    for child in &laid.children {
        rects(taffy, child, out);
    }
}

/// Lays `before` out, then `after` over it, and checks it comes out as `after` laid out afresh,
/// with nothing left over from `before`.
fn relaid(before: &Node, after: &Node) -> Laid {
    let mut kept: TaffyTree<Context> = TaffyTree::new();
    let old = tree(before, Words::base(1.0), &mut kept);
    compute(&mut kept, old.id);
    let laid = resync(after, Words::base(1.0), &mut kept, Some(old));
    compute(&mut kept, laid.id);
    let mut fresh: TaffyTree<Context> = TaffyTree::new();
    let new = tree(after, Words::base(1.0), &mut fresh);
    compute(&mut fresh, new.id);
    let (mut got, mut want) = (Vec::new(), Vec::new());
    rects(&kept, &laid, &mut got);
    rects(&fresh, &new, &mut want);
    assert_eq!(got, want);
    assert_eq!(kept.total_node_count(), fresh.total_node_count());
    laid
}

fn row(name: &str, width: f32) -> Node {
    div()
        .flex()
        .gap(4.0)
        .child(div().w(width).h(12.0))
        .child(text(SharedString::from(name.to_owned())))
}

fn ids(laid: &Laid, out: &mut Vec<NodeId>) {
    out.push(laid.id);
    for child in &laid.children {
        ids(child, out);
    }
}

#[test]
fn laying_out_the_same_again_keeps_every_node() {
    let node = || div().col().child(row("one", 20.0)).child(row("two", 30.0));
    let mut kept: TaffyTree<Context> = TaffyTree::new();
    let old = tree(&node(), Words::base(1.0), &mut kept);
    compute(&mut kept, old.id);
    let mut before = Vec::new();
    ids(&old, &mut before);
    let laid = resync(&node(), Words::base(1.0), &mut kept, Some(old));
    let mut after = Vec::new();
    ids(&laid, &mut after);
    assert_eq!(before, after);
    assert!(!kept.dirty(laid.id).unwrap());
    relaid(&node(), &node());
}

#[test]
fn laying_out_over_what_changed_comes_out_as_laid_afresh() {
    let before = div()
        .col()
        .child(row("one", 20.0))
        .child(row("two", 30.0))
        .child(row("three", 40.0));
    let longer = div()
        .col()
        .child(row("one", 20.0))
        .child(row("a longer two", 30.0))
        .child(row("three", 90.0))
        .child(row("four", 10.0));
    relaid(&before, &longer);
    let fewer = div().col().child(row("one", 50.0));
    relaid(&before, &fewer);
    let other = div()
        .col()
        .child(text(SharedString::from("words where a row was")))
        .child(row("two", 30.0));
    relaid(&before, &other);
}

fn rect(taffy: &TaffyTree<Context>, laid: &Laid) -> [f32; 4] {
    let layout = taffy.layout(laid.id).unwrap();
    [
        layout.location.x,
        layout.location.y,
        layout.size.width,
        layout.size.height,
    ]
}

#[test]
fn an_absolute_child_fills_what_holds_it() {
    let node = div()
        .w(200.0)
        .h(50.0)
        .child(div().absolute().inset(0.0))
        .child(div().absolute().top(0.0).left(0.0).h_full().w_share(0.25));
    let (taffy, laid) = layout(&node);
    assert_eq!(rect(&taffy, &laid.children[0]), [0.0, 0.0, 200.0, 50.0]);
    assert_eq!(rect(&taffy, &laid.children[1]), [0.0, 0.0, 50.0, 50.0]);
}

#[test]
fn a_track_inside_a_column_holds_its_fill() {
    let track = div()
        .w_full()
        .h(10.0)
        .child(div().absolute().top(0.0).left(0.0).h_full().w_share(0.5));
    let node = div().w(300.0).child(div().w_full().py(3.0).child(track));
    let (taffy, laid) = layout(&node);
    let track = &laid.children[0].children[0];
    assert_eq!(rect(&taffy, track), [0.0, 3.0, 300.0, 10.0]);
    assert_eq!(rect(&taffy, &track.children[0]), [0.0, 0.0, 150.0, 10.0]);
}

#[test]
fn a_growing_area_holds_its_absolute_chart() {
    let area = div()
        .flex_1()
        .min_h(40.0)
        .child(div().absolute().inset(0.0));
    let node = div().w(240.0).h(160.0).p(10.0).col().child(area);
    let (taffy, laid) = layout(&node);
    let area = &laid.children[0];
    assert_eq!(rect(&taffy, area), [10.0, 10.0, 220.0, 140.0]);
    assert_eq!(rect(&taffy, &area.children[0]), [0.0, 0.0, 220.0, 140.0]);
}

#[test]
fn a_pulsing_mark_never_fades_out_altogether() {
    use crate::components::badge::pulsed;
    assert_eq!(pulsed(0.0), 1.0);
    assert!((pulsed(0.5) - 0.45).abs() < 1e-5);
    assert_eq!(pulsed(1.0), pulsed(0.0));
}

#[test]
fn what_yields_takes_the_width_it_is_given_without_asking_for_more() {
    let panel = || {
        let field = div()
            .yields()
            .child(text("a message far longer than the panel it is in"));
        div()
            .col()
            .child(div().w(200.0).h(10.0))
            .child(div().col().child(field))
    };
    let (mut taffy, laid) = layout(&panel());
    compute(&mut taffy, laid.id);
    let width = taffy.layout(laid.id).unwrap().size.width;
    assert_eq!(width, 200.0);
    // As a panel is laid out: at the width it was measured to take.
    let (mut taffy, laid) = layout(&panel().w(width));
    compute(&mut taffy, laid.id);
    let field = &laid.children[1].children[0];
    assert_eq!(taffy.layout(field.id).unwrap().size.width, width);
}

#[test]
fn a_child_keeps_to_the_end_its_row_pushes_it_to() {
    let words = || div().child(text("words"));
    let spread = div().flex().justify_between().child(words()).child(words());
    assert_eq!(leaning(&spread, 0, 0.0), 0.0);
    assert_eq!(leaning(&spread, 1, 0.0), 1.0);
    let pushed = div().flex().child(words().flex_1()).child(words());
    assert_eq!(leaning(&pushed, 0, 0.0), 0.0);
    assert_eq!(leaning(&pushed, 1, 0.0), 1.0);
    let ended = div().flex().justify_end().child(words());
    assert_eq!(leaning(&ended, 0, 0.0), 1.0);
    assert_eq!(leaning(&words(), 0, 1.0), 1.0, "a box saying nothing");
    let centered = div().flex().justify_center().child(words());
    assert_eq!(leaning(&centered, 0, 1.0), 0.5);
}
