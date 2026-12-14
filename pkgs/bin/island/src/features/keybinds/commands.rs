use super::{
    picker::{Layout, Picker},
    runtime::Keybinds,
    state::State,
};
use crate::{
    components::list::{self, ROWS},
    features::Outcome,
    key::Key,
};

impl Keybinds {
    pub(super) fn handle_key(
        &self,
        state: &State,
        picker: &mut Picker,
        keystroke: &Key,
    ) -> Outcome {
        let matching = state.matching(&picker.selection.query, picker.tab);
        let layout = Layout::of(&matching);
        match keystroke.name.as_str() {
            "escape" => return Outcome::Close,
            "enter" => {
                let selected = picker
                    .selection
                    .selected
                    .min(layout.count.saturating_sub(1));
                if let Some(entry) = matching.get(selected) {
                    self.run(entry.run.clone());
                }
                return Outcome::Close;
            }
            "up" => picker.step(-1, &layout),
            "down" | "tab" => picker.step(1, &layout),
            "pageup" => picker.step(-(ROWS as i32), &layout),
            "pagedown" => picker.step(ROWS as i32, &layout),
            "backspace" => picker.search(|query| {
                query.pop();
            }),
            "u" if keystroke.control => picker.search(String::clear),
            _ => {
                if let Some(text) = list::typed(keystroke) {
                    picker.search(|query| query.push_str(text));
                }
            }
        }
        Outcome::Open
    }
}
