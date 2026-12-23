use crate::report::config_diff::compare::tests::texts;

use super::*;

#[test]
fn diffs_with_context_and_separate_hunks() {
    let old = (1..=20).map(|n| format!("line {n}\n")).collect::<String>();
    let new = old
        .replace("line 2\n", "line two\n")
        .replace("line 18\n", "line 18\nline 18b\n");
    let (lines, added, removed) = line_diff(&old, &new);
    assert_eq!((added, removed), (2, 1));
    assert_eq!(
        texts(&lines),
        [
            "@@ -1,5 +1,5 @@",
            " line 1",
            "-line 2",
            "+line two",
            " line 3",
            " line 4",
            " line 5",
            "@@ -16,5 +16,6 @@",
            " line 16",
            " line 17",
            " line 18",
            "+line 18b",
            " line 19",
            " line 20",
        ]
    );
    let (lines, added, removed) = line_diff("", "a\nb\n");
    assert_eq!((added, removed), (2, 0));
    assert_eq!(texts(&lines), ["@@ -0,0 +1,2 @@", "+a", "+b"]);
}

#[test]
fn truncates_huge_insertion_with_full_counts() {
    let inserted = 100_000;
    let new = (0..inserted).map(|n| format!("{n}\n")).collect::<String>();
    let (lines, added, removed) = line_diff("start\nend\n", &format!("start\n{new}end\n"));
    assert_eq!((added, removed), (inserted, 0));
    assert_eq!(lines.len(), MAX_DIFF_LINES + 1);
    let texts = texts(&lines);
    assert_eq!(texts[..3], ["@@ -1,2 +1,100002 @@", " start", "+0"]);
    // The header and two context lines join the insertions in the full diff.
    let hidden = 3 + inserted - MAX_DIFF_LINES;
    assert_eq!(
        texts.last().unwrap(),
        &format!("… {hidden} more diff lines not shown")
    );
}
