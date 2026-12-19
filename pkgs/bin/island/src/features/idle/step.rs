//! What happens, one after another, the longer nothing is touched.

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Step {
    Screensaver,
    Lock,
    ScreensOff,
    Suspend,
}

impl Step {
    pub const ALL: [Step; 4] = [
        Step::Screensaver,
        Step::Lock,
        Step::ScreensOff,
        Step::Suspend,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Step::Screensaver => "Screensaver",
            Step::Lock => "Lock",
            Step::ScreensOff => "Screens off",
            Step::Suspend => "Suspend",
        }
    }
}
