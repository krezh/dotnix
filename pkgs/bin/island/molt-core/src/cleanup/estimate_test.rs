use super::*;

#[test]
fn cleanup_estimate_parses_only_well_formed_entries() {
    assert_eq!(
        CleanupEstimate::parse("9448928460 1791820512\n"),
        Some(CleanupEstimate {
            bytes: 9_448_928_460,
            scanned_at: 1_791_820_512,
        })
    );
    assert_eq!(CleanupEstimate::parse(""), None);
    assert_eq!(CleanupEstimate::parse("12"), None);
    assert_eq!(CleanupEstimate::parse("x 1"), None);
    assert_eq!(CleanupEstimate::parse("1 2 3"), None);
}
