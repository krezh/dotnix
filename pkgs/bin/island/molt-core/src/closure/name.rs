pub fn split_store_name(path: &str) -> (&str, &str) {
    let file_name = path.rsplit('/').next().unwrap_or(path);
    let name = file_name
        .split_once('-')
        .filter(|(hash, _)| {
            hash.len() == 32 && hash.bytes().all(|byte| byte.is_ascii_alphanumeric())
        })
        .map_or(file_name, |(_, name)| name);
    let name = name.strip_suffix(".drv").unwrap_or(name);
    for (index, _) in name.match_indices('-') {
        if index == 0 {
            continue;
        }
        let suffix = &name[index + 1..];
        let starts_with_digit = suffix
            .bytes()
            .next()
            .is_some_and(|byte| byte.is_ascii_digit());
        let git_hash = (7..=40).contains(&suffix.len())
            && suffix.bytes().all(|byte| byte.is_ascii_hexdigit())
            && suffix.bytes().any(|byte| byte.is_ascii_alphabetic());
        if starts_with_digit || git_hash {
            return (&name[..index], suffix);
        }
    }
    (name, "")
}

pub fn compact_version(version: &str) -> String {
    const OUTPUT_SUFFIXES: &[&str] = &[
        "-fish-completions",
        "_fish-completions",
        "-fhsenv-profile",
        "-fhsenv-rootfs",
        "-libgcc",
        "-bwrap",
        "-extracted",
        "-patched",
        "-init",
        "-bin",
        "-dev",
        "-doc",
        "-info",
        "-lib",
        "-man",
        "-out",
        "-static",
        "-debug",
    ];
    OUTPUT_SUFFIXES
        .iter()
        .find_map(|suffix| {
            version
                .strip_suffix(suffix)
                .filter(|base| base.bytes().any(|byte| byte.is_ascii_digit()))
        })
        .unwrap_or(version)
        .to_owned()
}

pub fn compact_versions(mut old: &str, mut new: &str) -> (String, String) {
    while let (Some((old_base, old_suffix)), Some((new_base, new_suffix))) =
        (old.rsplit_once('-'), new.rsplit_once('-'))
    {
        if old_suffix != new_suffix
            || !old_suffix.chars().any(char::is_alphabetic)
            || !old_suffix
                .chars()
                .all(|character| character.is_alphanumeric() || matches!(character, '_' | '.'))
        {
            break;
        }
        old = old_base;
        new = new_base;
    }
    (old.to_owned(), new.to_owned())
}

#[cfg(test)]
#[path = "name_test.rs"]
mod tests;
