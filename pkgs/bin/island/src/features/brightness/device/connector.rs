use std::fs;

/// An EDID's base block, which tells monitors apart.
pub(super) const EDID_BLOCK: usize = 128;

/// Where the base block's four 18-byte descriptors start.
const DESCRIPTORS: usize = 54;
const DESCRIPTOR: usize = 18;
const PRODUCT_NAME: u8 = 0xFC;

pub(in crate::features::brightness) struct Connector {
    pub(in crate::features::brightness) name: String,
    pub(in crate::features::brightness) edid: Vec<u8>,
    /// The i2c adapter its monitor answers DDC/CI on, such as `i2c-5`, when the driver says.
    pub(in crate::features::brightness) adapter: Option<String>,
}

/// Each connected connector.
pub(in crate::features::brightness) fn connectors() -> Vec<Connector> {
    let Ok(entries) = fs::read_dir("/sys/class/drm") else {
        return Vec::new();
    };
    entries
        .flatten()
        .filter_map(|entry| {
            let name = connector_name(&entry.file_name().to_string_lossy())?;
            let path = entry.path();
            let connected = fs::read_to_string(path.join("status"))
                .is_ok_and(|status| status.trim() == "connected");
            connected.then(|| Connector {
                name,
                edid: fs::read(path.join("edid")).unwrap_or_default(),
                adapter: fs::read_link(path.join("ddc"))
                    .ok()
                    .and_then(|link| Some(link.file_name()?.to_string_lossy().into_owned())),
            })
        })
        .collect()
}

pub(in crate::features::brightness) fn is_plugged(
    connectors: &[Connector],
    name: &str,
    model: &str,
) -> bool {
    connectors.iter().any(|connector| {
        connector.name == name
            && (connector.edid.is_empty()
                || model_name(&connector.edid).unwrap_or_default() == model)
    })
}

/// `card1-DP-1` is `DP-1`; `card1` itself is no connector.
pub(in crate::features::brightness) fn connector_name(entry: &str) -> Option<String> {
    let (card, name) = entry.split_once('-')?;
    card.starts_with("card").then(|| name.to_owned())
}

/// The connector showing the monitor on i2c `adapter` with `edid`: the one whose DDC link is that
/// adapter, or else the first not yet `taken` with the same EDID base block, since identical
/// monitors without a serial share it.
pub(in crate::features::brightness) fn connector_for(
    connectors: &[Connector],
    adapter: &str,
    edid: &[u8],
    taken: &[String],
) -> Option<String> {
    if let Some(linked) = connectors
        .iter()
        .find(|connector| connector.adapter.as_deref() == Some(adapter))
    {
        return Some(linked.name.clone());
    }
    let base = edid.get(..EDID_BLOCK)?;
    connectors
        .iter()
        .filter(|connector| !taken.contains(&connector.name))
        .find(|connector| connector.edid.get(..EDID_BLOCK) == Some(base))
        .map(|connector| connector.name.clone())
}

/// The model name an EDID's base block gives, such as `DELL U2723QE`.
pub(super) fn model_name(edid: &[u8]) -> Option<String> {
    edid.get(DESCRIPTORS..EDID_BLOCK - 2)?
        .as_chunks::<DESCRIPTOR>()
        .0
        .iter()
        .find(|descriptor| descriptor[..2] == [0, 0] && descriptor[3] == PRODUCT_NAME)
        .map(|descriptor| {
            descriptor[5..]
                .iter()
                .filter(|&&byte| byte != b'\n')
                .map(|&byte| char::from(byte))
                .collect::<String>()
                .trim()
                .to_owned()
        })
}

#[cfg(test)]
#[path = "connector_test.rs"]
mod tests;
