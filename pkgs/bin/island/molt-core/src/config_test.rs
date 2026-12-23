use super::*;
#[test]
fn parses_toml_escaping_and_validates_values() {
    let config = parse_config(
        r#"
                flake_dir = "/tmp/flake"
                nixos_flake = "host \"quoted\""
                sans_font = "left over from the GTK app"
                rounding = 12
            "#,
    )
    .unwrap();
    assert_eq!(config.nixos_flake, "host \"quoted\"");
    assert_eq!(config.cleanup.keep_generations, 3);
    assert_eq!(config.cleanup.journal_max_age, "14d");
    assert!(
        parse_config(
            r#"flake_dir = "/tmp/flake"
                   nixos_flake = """#
        )
        .is_err()
    );
    assert!(
        parse_config(
            r#"flake_dir = "/tmp/flake"
                   nixos_flake = "host"
                   [cleanup]
                   keep_generations = 0
                   journal_max_age = "--vacuum-size=1""#
        )
        .is_err()
    );
}
