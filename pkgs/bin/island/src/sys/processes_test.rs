#[test]
fn program_names_drop_nix_wrapper_decoration() {
    use super::program_name;
    assert_eq!(program_name(".zen-twilight-wrapped"), "zen-twilight");
    assert_eq!(program_name(".Hyprland-wrapp"), "Hyprland");
    assert_eq!(program_name(".island-wrapped"), "island");
    assert_eq!(program_name("pipewire"), "pipewire");
    assert_eq!(program_name("gtk-wrapper"), "gtk-wrapper");
}
