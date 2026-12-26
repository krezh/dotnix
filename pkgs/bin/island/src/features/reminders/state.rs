use chrono::{Local, TimeZone};

use super::Reminders;
use crate::{
    control::{Row, Shown},
    features::{
        Feature,
        notice::{Notice, Origin},
    },
};

pub(super) struct Reminder {
    pub id: i64,
    pub due_ms: i64,
    pub message: String,
}

impl Reminder {
    pub fn row(&self) -> Row {
        let date = Local
            .timestamp_millis_opt(self.due_ms)
            .single()
            .map_or_else(
                || self.due_ms.to_string(),
                |at| at.format("%Y-%m-%d %H:%M:%S %z").to_string(),
            );
        Row::new(
            format!("Reminder {}", self.id),
            Shown::Text(format!("{date} · {}", self.message)),
        )
    }

    pub fn notice(self) -> Notice {
        let origin = Origin {
            feature: Reminders::NAME.into(),
            source: "Reminders".into(),
            key: self.id.to_string(),
        };
        Notice::new(origin, "Island", "Reminder", self.message)
    }
}
