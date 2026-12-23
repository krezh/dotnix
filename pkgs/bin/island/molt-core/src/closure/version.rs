use std::cmp::Ordering;

pub fn compare_versions(left: &str, right: &str) -> Ordering {
    let mut left = Components(left);
    let mut right = Components(right);
    loop {
        let left = left.next();
        let right = right.next();
        if left.is_none() && right.is_none() {
            return Ordering::Equal;
        }
        let ordering = compare_components(left.unwrap_or_default(), right.unwrap_or_default());
        if ordering != Ordering::Equal {
            return ordering;
        }
    }
}

struct Components<'a>(&'a str);

impl<'a> Iterator for Components<'a> {
    type Item = &'a str;

    fn next(&mut self) -> Option<Self::Item> {
        self.0 = self.0.trim_start_matches(['.', '-']);
        let first = self.0.bytes().next()?;
        let numeric = first.is_ascii_digit();
        let end = self
            .0
            .bytes()
            .position(|byte| matches!(byte, b'.' | b'-') || byte.is_ascii_digit() != numeric)
            .unwrap_or(self.0.len());
        let (component, rest) = self.0.split_at(end);
        self.0 = rest;
        Some(component)
    }
}

fn compare_components(left: &str, right: &str) -> Ordering {
    // Nix treats a component as numeric only when it fits in a signed int.
    let left_number = left.parse::<i32>().ok();
    let right_number = right.parse::<i32>().ok();
    if let (Some(left), Some(right)) = (left_number, right_number) {
        left.cmp(&right)
    } else if (left.is_empty() && right_number.is_some()) || (left == "pre" && right != "pre") {
        Ordering::Less
    } else if right == "pre" && left != "pre" {
        Ordering::Greater
    } else if right_number.is_some() {
        Ordering::Less
    } else if left_number.is_some() {
        Ordering::Greater
    } else {
        left.cmp(right)
    }
}

#[cfg(test)]
#[path = "version_test.rs"]
mod tests;
