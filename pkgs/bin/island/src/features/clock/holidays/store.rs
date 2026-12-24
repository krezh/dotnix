//! What the panel changes about holidays, kept beside the calendars: the countries added there,
//! and each country's region, categories and color.

use rusqlite::params;

use super::super::store::DB;
use crate::time;

pub const ON: &str = "holidays";
pub const COLOR_DATE: &str = "holiday_color_date";
pub const LANGUAGE: &str = "holiday_language";

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Row {
    pub country: String,
    /// Added in the panel, rather than only changed there.
    pub added: bool,
    pub region: Option<String>,
    pub categories: Option<Vec<String>>,
    pub color: Option<String>,
}

/// One thing about a country to keep.
pub enum Change<'a> {
    Region(&'a str),
    Categories(&'a [String]),
    Color(&'a str),
}

/// In the order they were added.
pub fn rows() -> Result<Vec<Row>, String> {
    DB.with("read the holidays' countries", |db| {
        let mut statement = db.prepare(
            "SELECT country, added, region, categories, color FROM holiday_country
             ORDER BY added, rowid",
        )?;
        let rows = statement.query_map([], |row| {
            Ok(Row {
                country: row.get(0)?,
                added: row.get::<_, Option<i64>>(1)?.is_some(),
                region: row.get(2)?,
                categories: row.get::<_, Option<String>>(3)?.map(|all| {
                    all.split(',')
                        .filter(|each| !each.is_empty())
                        .map(str::to_owned)
                        .collect()
                }),
                color: row.get(4)?,
            })
        })?;
        rows.collect::<rusqlite::Result<Vec<_>>>()
    })
}

pub fn add(country: &str, color: &str) -> Result<(), String> {
    DB.with("add the country", |db| {
        db.execute(
            "INSERT OR REPLACE INTO holiday_country (country, added, color) VALUES (?1, ?2, ?3)",
            params![country, time::now(), color],
        )
    })
    .map(drop)
}

pub fn remove(country: &str) -> Result<(), String> {
    DB.with("remove the country", |db| {
        db.execute(
            "DELETE FROM holiday_country WHERE country = ?1",
            params![country],
        )
    })
    .map(drop)
}

pub fn change(country: &str, change: &Change) -> Result<(), String> {
    let (column, value) = match change {
        Change::Region(region) => ("region", (*region).to_owned()),
        Change::Categories(categories) => ("categories", categories.join(",")),
        Change::Color(color) => ("color", (*color).to_owned()),
    };
    DB.with("change the country's holidays", |db| {
        db.execute(
            &format!(
                "INSERT INTO holiday_country (country, {column}) VALUES (?1, ?2)
                 ON CONFLICT (country) DO UPDATE SET {column} = excluded.{column}"
            ),
            params![country, value],
        )
    })
    .map(drop)
}
