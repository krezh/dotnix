use std::time::Duration;

use serde::Deserialize;
use serde_json::Value;

pub const PAGE_SIZE: usize = 50;
pub const RESULT_WINDOW: usize = 10_000;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SearchScope {
    All,
    Packages,
    NixOsOptions,
    HomeManagerOptions,
}

struct ScopeDetails {
    label: &'static str,
    prefixes: &'static [&'static str],
    types: &'static [&'static str],
}

impl SearchScope {
    pub const ALL: [Self; 4] = [
        Self::All,
        Self::Packages,
        Self::NixOsOptions,
        Self::HomeManagerOptions,
    ];

    pub const fn label(self) -> &'static str {
        self.details().label
    }

    pub fn types(self) -> &'static [&'static str] {
        self.details().types
    }

    const fn details(self) -> ScopeDetails {
        const PACKAGE: &str = "package";
        const NIXOS: &str = "option";
        const HOME_MANAGER: &str = "home-manager-option";
        match self {
            Self::All => ScopeDetails {
                label: "All",
                prefixes: &[],
                types: &[PACKAGE, NIXOS, HOME_MANAGER],
            },
            Self::Packages => ScopeDetails {
                label: "Packages",
                prefixes: &["p:", "pkg:"],
                types: &[PACKAGE],
            },
            Self::NixOsOptions => ScopeDetails {
                label: "NixOS",
                prefixes: &["o:", "nixos:"],
                types: &[NIXOS],
            },
            Self::HomeManagerOptions => ScopeDetails {
                label: "Home Manager",
                prefixes: &["hm:", "home:"],
                types: &[HOME_MANAGER],
            },
        }
    }

    pub fn index(self) -> usize {
        Self::ALL.iter().position(|scope| *scope == self).unwrap()
    }
}

/// Splits a leading scope prefix (`p:`, `o:`, `hm:` and their long forms) off the typed text.
pub fn scoped_query(text: &str) -> (Option<SearchScope>, &str) {
    let trimmed = text.trim_start();
    for scope in SearchScope::ALL {
        for prefix in scope.details().prefixes {
            if trimmed
                .get(..prefix.len())
                .is_some_and(|head| head.eq_ignore_ascii_case(prefix))
            {
                return (Some(scope), trimmed[prefix.len()..].trim_start());
            }
        }
    }
    (None, text)
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SearchRequest {
    pub generation: u64,
    pub query: String,
    pub scope: SearchScope,
    pub offset: usize,
}

#[derive(Clone, Debug, PartialEq)]
pub enum SearchResultItem {
    Package(PackageHit),
    NixOsOption(OptionHit),
    HomeManagerOption(OptionHit),
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct PackageHit {
    #[serde(rename = "package_attr_name")]
    pub attr_name: String,
    #[serde(rename = "package_pversion", default)]
    pub version: Option<String>,
    #[serde(rename = "package_description", default)]
    pub description: Option<String>,
    #[serde(rename = "package_position", default)]
    pub position: Option<String>,
    #[serde(
        rename = "package_programs",
        default,
        deserialize_with = "nullable_list"
    )]
    pub programs: Vec<String>,
    #[serde(
        rename = "package_license_set",
        default,
        deserialize_with = "nullable_list"
    )]
    pub licenses: Vec<String>,
    #[serde(rename = "package_homepage", default)]
    pub homepage: Value,
}

fn nullable_list<'de, D: serde::Deserializer<'de>>(
    deserializer: D,
) -> Result<Vec<String>, D::Error> {
    Ok(Option::<Vec<String>>::deserialize(deserializer)?.unwrap_or_default())
}

impl PackageHit {
    pub fn homepage_url(&self) -> Option<&str> {
        fn valid(value: &Value) -> Option<&str> {
            value.as_str().filter(|url| {
                !url.chars().any(char::is_whitespace)
                    && url.split_once("://").is_some_and(|(scheme, rest)| {
                        let scheme = scheme.to_ascii_lowercase();
                        let authority = rest.split(['/', '?', '#']).next().unwrap_or_default();
                        let host = authority
                            .rsplit_once('@')
                            .map_or(authority, |(_, host)| host)
                            .split(':')
                            .next()
                            .unwrap_or_default();
                        matches!(scheme.as_str(), "https" | "http") && !host.is_empty()
                    })
            })
        }
        match &self.homepage {
            Value::Array(values) => values.iter().find_map(valid),
            value => valid(value),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct OptionHit {
    #[serde(rename = "option_name")]
    pub name: String,
    #[serde(rename = "option_description", default)]
    pub description: Option<String>,
    #[serde(rename = "option_type", default)]
    pub option_type: Option<String>,
    #[serde(rename = "option_source", default)]
    pub source: Option<String>,
    #[serde(rename = "option_default", default)]
    pub default_value: Value,
    #[serde(rename = "option_example", default)]
    pub example: Value,
}

impl OptionHit {
    /// A value to put after `name =` in a copied snippet: `true` for a switch, else the example,
    /// the default, or an empty value of the option's type.
    fn placeholder(&self) -> String {
        let kind = self.option_type.as_deref().unwrap_or_default();
        if kind == "boolean" {
            return "true".into();
        }
        nix_text(&self.example)
            .or_else(|| nix_text(&self.default_value))
            .unwrap_or_else(|| {
                if kind.starts_with("list of") {
                    "[ ]"
                } else if kind.starts_with("attribute set")
                    || kind.starts_with("lazy attribute set")
                {
                    "{ }"
                } else if kind.starts_with("string") || kind.starts_with("strings") {
                    "\"\""
                } else {
                    "null"
                }
                .into()
            })
    }
}

/// The catalog stores defaults and examples as Nix source text; rendered Markdown is prose, not
/// a value.
fn nix_text(value: &Value) -> Option<String> {
    match value {
        Value::String(text) if !text.trim_start().starts_with("<rendered-html>") => {
            let text = text.trim().trim_end_matches(';').trim_end();
            (!text.is_empty()).then(|| text.to_owned())
        }
        Value::Bool(_) | Value::Number(_) => Some(value.to_string()),
        _ => None,
    }
}

/// A repository-relative path that is safe to append to a GitHub blob URL.
fn repository_path(path: &str) -> Option<&str> {
    (!path.is_empty()
        && !path.starts_with('/')
        && !path.split('/').any(|part| part.is_empty() || part == "..")
        && path
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || b"-_./+".contains(&byte)))
    .then_some(path)
}

impl SearchResultItem {
    pub fn name(&self) -> &str {
        match self {
            Self::Package(hit) => &hit.attr_name,
            Self::NixOsOption(hit) | Self::HomeManagerOption(hit) => &hit.name,
        }
    }

    /// Nix to paste into a configuration: the package reference or an option assignment.
    pub fn snippet(&self) -> String {
        match self {
            Self::Package(hit) => format!("pkgs.{}", hit.attr_name),
            Self::NixOsOption(hit) | Self::HomeManagerOption(hit) => {
                format!("{} = {};", hit.name, hit.placeholder())
            }
        }
    }

    /// The declaration on GitHub. nixpkgs links use the catalog's revision when it is known;
    /// the catalog does not record which Home Manager commit it indexed.
    pub fn source_url(&self, revision: Option<&str>) -> Option<String> {
        let nixpkgs = |path: &str, line: Option<&str>| {
            let path = repository_path(path)?;
            let line = line.map_or_else(String::new, |line| format!("#L{line}"));
            Some(format!(
                "https://github.com/NixOS/nixpkgs/blob/{}/{path}{line}",
                revision.unwrap_or("nixos-unstable")
            ))
        };
        match self {
            Self::Package(hit) => {
                let position = hit.position.as_deref()?;
                match position.rsplit_once(':') {
                    Some((path, line))
                        if !line.is_empty() && line.bytes().all(|byte| byte.is_ascii_digit()) =>
                    {
                        nixpkgs(path, Some(line))
                    }
                    _ => nixpkgs(position, None),
                }
            }
            Self::NixOsOption(hit) => nixpkgs(hit.source.as_deref()?, None),
            Self::HomeManagerOption(hit) => {
                let path = repository_path(hit.source.as_deref()?)?;
                Some(format!(
                    "https://github.com/nix-community/home-manager/blob/master/{path}"
                ))
            }
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct SearchResults {
    pub total: usize,
    pub elapsed: Duration,
    pub items: Vec<SearchResultItem>,
    /// The nixpkgs commit the catalog index was built from.
    pub revision: Option<String>,
}

#[cfg(test)]
#[path = "model_test.rs"]
mod tests;
