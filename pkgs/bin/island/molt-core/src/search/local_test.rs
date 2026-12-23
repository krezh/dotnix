use serde_json::json;

use super::*;

fn config(home_flake: Option<&str>) -> Config {
    toml::from_str(&format!(
        "flake_dir = \"/flake\"\nnixos_flake = \"host\"\n{}",
        home_flake.map_or_else(String::new, |home| format!("home_flake = \"{home}\"\n"))
    ))
    .unwrap()
}

fn item(kind: &str, name: &str) -> SearchResultItem {
    let field = if kind == "package" {
        "package_attr_name"
    } else {
        "option_name"
    };
    let source = json!({ field: name });
    match kind {
        "package" => SearchResultItem::Package(serde_json::from_value(source).unwrap()),
        "option" => SearchResultItem::NixOsOption(serde_json::from_value(source).unwrap()),
        _ => SearchResultItem::HomeManagerOption(serde_json::from_value(source).unwrap()),
    }
}

#[test]
fn plans_attributes_for_each_kind_of_result() {
    let nixos = config(None);
    assert_eq!(
        plan(&nixos, &item("package", "python313Packages.requests"), "me")
            .unwrap()
            .0,
        "nixosConfigurations.host.pkgs.python313Packages.requests"
    );
    assert_eq!(
        plan(&nixos, &item("option", "services.nginx.enable"), "me").unwrap(),
        (
            "nixosConfigurations.host.options.services.nginx.enable".into(),
            SET_IN_CONFIGURATION,
            true
        )
    );
    assert_eq!(
        plan(&nixos, &item("home", "programs.git.enable"), "me").unwrap(),
        (
            "nixosConfigurations.host.config.home-manager.users.me.programs.git.enable".into(),
            "v: v",
            false
        )
    );
    assert_eq!(
        plan(
            &config(Some("me@host")),
            &item("home", "programs.git.enable"),
            "me"
        )
        .unwrap()
        .0,
        "homeConfigurations.me@host.options.programs.git.enable"
    );
    for name in [
        "services.nginx.virtualHosts.<name>.root",
        "a.\"b\".c",
        "a..b",
        "1a",
    ] {
        assert!(plan(&nixos, &item("option", name), "me").is_err(), "{name}");
    }
    assert!(plan(&nixos, &item("home", "programs.git.enable"), "").is_err());
}

#[test]
fn reports_the_causing_error_and_bounds_values() {
    assert_eq!(
        last_error("error:\n  … while evaluating\n\n  error: attribute 'x' missing\n"),
        "error: attribute 'x' missing"
    );
    assert_eq!(last_error("warning: dirty\n"), "warning: dirty");
    assert_eq!(last_error(""), "nix eval failed");
    assert_eq!(shown(&json!("15.2.0")), "15.2.0");
    assert_eq!(shown(&json!(["a"])), "[\n  \"a\"\n]");
    assert_eq!(
        shown(&json!("x".repeat(MAX_SHOWN + 5))).chars().count(),
        MAX_SHOWN + 1
    );
}
