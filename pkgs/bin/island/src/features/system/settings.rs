use serde::Deserialize;

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub(super) struct Settings {
    pub(super) storage: Storage,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub(super) struct Storage {
    /// Mount points the Storage tile shows, in this order; empty shows every one not hidden.
    partitions: Vec<String>,
    /// Mount points the Storage tile leaves out when `partitions` is empty.
    hidden_partitions: Vec<String>,
}

impl Default for Storage {
    fn default() -> Self {
        Self {
            partitions: Vec::new(),
            hidden_partitions: vec!["/boot".to_owned()],
        }
    }
}

impl Storage {
    /// In the order they are shown.
    pub(super) fn shown_partitions<'a, T>(
        &self,
        all: &'a [T],
        mount_of: impl Fn(&T) -> &str,
    ) -> Vec<&'a T> {
        if self.partitions.is_empty() {
            all.iter()
                .filter(|item| {
                    !self
                        .hidden_partitions
                        .iter()
                        .any(|hidden| hidden == mount_of(item))
                })
                .collect()
        } else {
            self.partitions
                .iter()
                .filter_map(|mount| all.iter().find(|item| mount_of(item) == mount))
                .collect()
        }
    }
}

#[cfg(test)]
#[path = "settings_test.rs"]
mod tests;
