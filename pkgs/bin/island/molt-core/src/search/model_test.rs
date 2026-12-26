use serde_json::json;

use super::*;

fn option(name: &str, kind: Option<&str>, default: Value, example: Value) -> OptionHit {
    OptionHit {
        name: name.into(),
        description: None,
        option_type: kind.map(str::to_owned),
        source: Some("nixos/modules/services/web-servers/nginx/default.nix".into()),
        default_value: default,
        example,
    }
}

#[test]
fn prefixes_select_a_scope_and_are_stripped() {
    assert_eq!(
        scoped_query("p: ripgrep"),
        (Some(SearchScope::Packages), "ripgrep")
    );
    assert_eq!(
        scoped_query("  HM:programs.git"),
        (Some(SearchScope::HomeManagerOptions), "programs.git")
    );
    assert_eq!(
        scoped_query("nixos:nginx"),
        (Some(SearchScope::NixOsOptions), "nginx")
    );
    assert_eq!(scoped_query("python3"), (None, "python3"));
    assert_eq!(scoped_query("hmm"), (None, "hmm"));
    assert_eq!(scoped_query("é:"), (None, "é:"));
}

#[test]
fn snippets_pick_a_value_that_fits_the_option() {
    let item = |hit| SearchResultItem::NixOsOption(hit).snippet();
    assert_eq!(
        item(option(
            "a.enable",
            Some("boolean"),
            json!("false"),
            json!("true")
        )),
        "a.enable = true;"
    );
    assert_eq!(
        item(option(
            "a.hosts",
            Some("attribute set of (submodule)"),
            json!("{ }"),
            json!("{\n  x = { };\n};\n")
        )),
        "a.hosts = {\n  x = { };\n};"
    );
    assert_eq!(
        item(option(
            "a.list",
            Some("list of string"),
            Value::Null,
            Value::Null
        )),
        "a.list = [ ];"
    );
    assert_eq!(
        item(option(
            "a.user",
            Some("string"),
            json!("\"nginx\""),
            Value::Null
        )),
        "a.user = \"nginx\";"
    );
    assert_eq!(
        item(option(
            "a.port",
            Some("16 bit unsigned integer"),
            json!("8080"),
            json!("<rendered-html><p>A port</p></rendered-html>")
        )),
        "a.port = 8080;"
    );
    assert_eq!(
        item(option(
            "a.package",
            Some("package"),
            Value::Null,
            Value::Null
        )),
        "a.package = null;"
    );
    let package = serde_json::from_value(json!({"package_attr_name": "ripgrep"})).unwrap();
    assert_eq!(SearchResultItem::Package(package).snippet(), "pkgs.ripgrep");
}

#[test]
fn source_links_point_at_the_indexed_revision() {
    let package = |position: &str| {
        SearchResultItem::Package(
            serde_json::from_value(json!({
                "package_attr_name": "ripgrep",
                "package_position": position,
            }))
            .unwrap(),
        )
    };
    assert_eq!(
        package("pkgs/by-name/ri/ripgrep/package.nix:66")
            .source_url(Some("02c087f3"))
            .as_deref(),
        Some(
            "https://github.com/NixOS/nixpkgs/blob/02c087f3/pkgs/by-name/ri/ripgrep/package.nix#L66"
        )
    );
    assert_eq!(
        package("pkgs/top-level/all-packages.nix")
            .source_url(None)
            .as_deref(),
        Some(
            "https://github.com/NixOS/nixpkgs/blob/nixos-unstable/pkgs/top-level/all-packages.nix"
        )
    );
    for invalid in ["/nix/store/x/default.nix:1", "../etc/passwd", "a b.nix", ""] {
        assert_eq!(package(invalid).source_url(None), None, "{invalid}");
    }
    let nixos = option("a", None, Value::Null, Value::Null);
    assert_eq!(
        SearchResultItem::NixOsOption(nixos.clone())
            .source_url(Some("abc"))
            .as_deref(),
        Some(
            "https://github.com/NixOS/nixpkgs/blob/abc/nixos/modules/services/web-servers/nginx/default.nix"
        )
    );
    let home = OptionHit {
        source: Some("modules/programs/git.nix".into()),
        ..nixos
    };
    assert_eq!(
        SearchResultItem::HomeManagerOption(home)
            .source_url(Some("abc"))
            .as_deref(),
        Some("https://github.com/nix-community/home-manager/blob/master/modules/programs/git.nix")
    );
}

#[test]
fn all_searches_the_union_of_the_named_scopes() {
    let types = SearchScope::ALL
        .into_iter()
        .filter(|scope| *scope != SearchScope::All)
        .flat_map(SearchScope::types)
        .copied()
        .collect::<Vec<_>>();
    assert_eq!(types, SearchScope::All.types());
}
