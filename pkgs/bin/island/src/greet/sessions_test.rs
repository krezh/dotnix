use super::{Session, last, parse, remember};

const HYPRLAND: &str = "[Desktop Entry]
Name=Hyprland
Comment=An intelligent dynamic tiling Wayland compositor
Exec=/nix/store/abc-hyprland/bin/start-hyprland
Type=Application
DesktopNames=Hyprland
";

#[test]
fn reads_a_session() {
    let session = parse("hyprland", HYPRLAND).unwrap();
    assert_eq!(session.name, "Hyprland");
    assert_eq!(session.exec, ["/nix/store/abc-hyprland/bin/start-hyprland"]);
    assert_eq!(
        session.env(),
        [
            "XDG_SESSION_TYPE=wayland",
            "XDG_SESSION_DESKTOP=hyprland",
            "XDG_CURRENT_DESKTOP=Hyprland"
        ]
    );
}

#[test]
fn leaves_out_field_codes_and_joins_names() {
    let text = "[Desktop Entry]\nName=X\nExec=run --flag %U\nDesktopNames=A;B;\n";
    let session = parse("x", text).unwrap();
    assert_eq!(session.exec, ["run", "--flag"]);
    assert_eq!(session.names, "A:B");
}

fn exec(line: &str) -> Option<Vec<String>> {
    parse("x", &format!("[Desktop Entry]\nExec={line}\n")).map(|session| session.exec)
}

#[test]
fn keeps_quoted_words_whole() {
    assert_eq!(
        exec(r#""/path with spaces/session" --arg "hello world" %U"#).unwrap(),
        ["/path with spaces/session", "--arg", "hello world"]
    );
    assert_eq!(
        exec(r#"run "" --to=" a ""#).unwrap(),
        ["run", "", "--to= a "]
    );
}

#[test]
fn undoes_escapes() {
    assert_eq!(
        exec(r#"run "say \\"hi\\"" "\\$HOME" "\\`x\\`" "a\\\\b""#).unwrap(),
        ["run", r#"say "hi""#, "$HOME", "`x`", r"a\b"]
    );
    assert_eq!(exec(r#""tab\there""#).unwrap(), ["tab\there"]);
}

#[test]
fn leaves_out_quoted_and_inner_field_codes() {
    assert_eq!(
        exec(r#"run %f "%U" --file=%u 100%% %"#).unwrap(),
        ["run", "--file=", "100%", "%"]
    );
}

#[test]
fn skips_an_open_quote() {
    assert_eq!(exec(r#"run "unclosed"#), None);
    assert_eq!(exec("%U %f"), None);
}

#[test]
fn skips_hidden_and_empty_ones() {
    assert_eq!(
        parse("a", "[Desktop Entry]\nName=A\nExec=a\nHidden=true\n"),
        None
    );
    assert_eq!(parse("a", "[Desktop Entry]\nName=A\n"), None);
    assert_eq!(parse("a", "[Other]\nExec=a\n"), None);
}

#[test]
fn falls_back_to_the_file_name() {
    let session = parse("sway", "[Desktop Entry]\nExec=sway\n").unwrap();
    assert_eq!(session.name, "sway");
    assert_eq!(session.env().len(), 2);
}

#[test]
fn remembers_the_last_one() {
    let dir = std::env::temp_dir().join(format!("island-sessions-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let session = |desktop: &str| Session {
        name: desktop.to_owned(),
        exec: vec![desktop.to_owned()],
        desktop: desktop.to_owned(),
        names: String::new(),
    };
    let sessions = [session("hyprland"), session("umbriel")];
    assert_eq!(last(&sessions, &dir), 0);
    remember(&sessions[1], &dir).unwrap();
    assert_eq!(last(&sessions, &dir), 1);
    std::fs::remove_dir_all(dir).unwrap();
}
