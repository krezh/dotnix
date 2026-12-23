use super::*;

#[test]
fn reads_escapes() {
    assert_eq!(
        unescaped(r"Main St 1\nTown\, X\; \\ \q"),
        "Main St 1\nTown, X; \\ \\q"
    );
}

#[test]
fn joins_lines() {
    assert_eq!(
        one_line("Café Nord,\r\n  Main St 1 \n\n111 22 Town\n").as_deref(),
        Some("Café Nord, Main St 1, 111 22 Town")
    );
    assert_eq!(one_line(" \n "), None);
}
