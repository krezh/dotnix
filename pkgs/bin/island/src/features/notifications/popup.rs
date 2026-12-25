use super::{
    Cards, Notifications, State,
    card::{self, Look},
    notification::Reason,
};
use crate::{components::pieces::Piece, features::PanelCx};

#[cfg(test)]
#[path = "popup_test.rs"]
mod tests;

impl Notifications {
    /// One for each, in the order they came, the newest first.
    pub(super) fn popup_pieces(&self, state: &State, p: &PanelCx<'_>) -> Vec<Piece> {
        let Some(cards) = p.local::<Cards>() else {
            return Vec::new();
        };
        cards
            .toasts
            .cards()
            .iter()
            .map(|shown| {
                if let Some(after) = card::next_label_change(shown.notification.received) {
                    p.redraw_in(after);
                }
                let id = shown.id;
                let look = Look {
                    lead: card::lead(&shown.notification, p),
                    corner: card::corner(&shown.notification, p),
                    countdown: shown.countdown(),
                    hidden: self.hidden(state, &shown.notification),
                    activate: p.on_local::<Self>(move |notifications, cards| {
                        notifications.activate_card(cards, id)
                    }),
                    dismiss: p.on_local::<Self>(move |notifications, cards| {
                        notifications.dismiss_card(cards, id, Reason::Dismissed);
                    }),
                    invoke: card::invoke(&shown.notification, |key| {
                        p.on_local::<Self>(move |notifications, cards| {
                            notifications.invoke_card(cards, id, &key)
                        })
                    }),
                };
                Piece {
                    width: Some(card::MIN_W),
                    queues: true,
                    ..Piece::filled(format!("toast-{id}"), card::toast(shown, look))
                }
            })
            .collect()
    }
}
