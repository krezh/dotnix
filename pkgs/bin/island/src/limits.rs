//! Limits on what the config can hold, stated where a setting is defined, as
//! `#[serde(deserialize_with = "within::<0, 1, _, _>")]`. Reading the config is what checks them.

use serde::{Deserialize, Deserializer, de::Error as _};

/// Reads a setting written as text into what it stands for.
pub fn read_as<'de, T, D>(
    deserializer: D,
    read: impl FnOnce(&str) -> Result<T, String>,
) -> Result<T, D::Error>
where
    D: Deserializer<'de>,
{
    read(&String::deserialize(deserializer)?).map_err(D::Error::custom)
}

/// Text a setting can hold, alone or as a list of them.
pub trait Filled {
    fn is_filled(&self) -> bool;
}

impl Filled for String {
    fn is_filled(&self) -> bool {
        !self.trim().is_empty()
    }
}

impl<T: Filled> Filled for Vec<T> {
    fn is_filled(&self) -> bool {
        self.iter().all(Filled::is_filled)
    }
}

/// More than blanks; a list can be empty, but nothing in it.
pub fn filled<'de, T, D>(deserializer: D) -> Result<T, D::Error>
where
    T: Deserialize<'de> + Filled,
    D: Deserializer<'de>,
{
    let value = T::deserialize(deserializer)?;
    if value.is_filled() {
        Ok(value)
    } else {
        Err(D::Error::custom("must not be empty"))
    }
}

/// A program followed by its arguments, if any.
pub fn program<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Vec<String>, D::Error> {
    let words = Vec::<String>::deserialize(deserializer)?;
    if words.first().is_some_and(Filled::is_filled) {
        Ok(words)
    } else {
        Err(D::Error::custom(
            "must be a program followed by any arguments",
        ))
    }
}

/// A list with nothing in it twice.
pub fn distinct<'de, T, D>(deserializer: D) -> Result<Vec<T>, D::Error>
where
    T: Deserialize<'de> + PartialEq,
    D: Deserializer<'de>,
{
    let all = Vec::<T>::deserialize(deserializer)?;
    if all
        .iter()
        .enumerate()
        .any(|(index, each)| all[..index].contains(each))
    {
        return Err(D::Error::custom("must not hold anything twice"));
    }
    Ok(all)
}

/// A number a setting can hold, or the lack of one where it may be left out.
pub trait Limited {
    fn number(&self) -> Option<f64>;
}

macro_rules! limited {
    ($($number:ty),*) => {
        $(impl Limited for $number {
            fn number(&self) -> Option<f64> {
                Some(*self as f64)
            }
        })*
    };
}

limited!(f32, f64, u8, u32, u64, usize);

impl<T: Limited> Limited for Option<T> {
    fn number(&self) -> Option<f64> {
        self.as_ref().and_then(Limited::number)
    }
}

fn checked<'de, T, D>(
    deserializer: D,
    allowed: impl Fn(f64) -> bool,
    limits: impl Fn() -> String,
) -> Result<T, D::Error>
where
    T: Deserialize<'de> + Limited,
    D: Deserializer<'de>,
{
    let value = T::deserialize(deserializer)?;
    if value.number().is_none_or(allowed) {
        Ok(value)
    } else {
        Err(D::Error::custom(format!("must be {}", limits())))
    }
}

/// From `LEAST` to `MOST`, both included.
pub fn within<'de, const LEAST: i64, const MOST: i64, T, D>(deserializer: D) -> Result<T, D::Error>
where
    T: Deserialize<'de> + Limited,
    D: Deserializer<'de>,
{
    checked(
        deserializer,
        |value| (LEAST as f64..=MOST as f64).contains(&value),
        || format!("from {LEAST} to {MOST}"),
    )
}

pub fn at_least<'de, const LEAST: i64, T, D>(deserializer: D) -> Result<T, D::Error>
where
    T: Deserialize<'de> + Limited,
    D: Deserializer<'de>,
{
    checked(
        deserializer,
        |value| value >= LEAST as f64,
        || format!("at least {LEAST}"),
    )
}

pub fn above<'de, const LIMIT: i64, T, D>(deserializer: D) -> Result<T, D::Error>
where
    T: Deserialize<'de> + Limited,
    D: Deserializer<'de>,
{
    checked(
        deserializer,
        |value| value > LIMIT as f64,
        || format!("above {LIMIT}"),
    )
}

#[cfg(test)]
#[path = "limits_test.rs"]
mod tests;
