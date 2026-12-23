use super::*;
#[test]
fn extracts_originating_nix_build_error() {
    let stderr = br#"@nix {"action":"msg","level":1,"raw_msg":"warning: deprecated option"}
@nix {"action":"msg","level":0,"raw_msg":"linking '/nix/store/system_fish-completions/uptime.fish' to '/nix/store/.links/content-address' not allowed"}
@nix {"action":"msg","level":0,"raw_msg":"\u001b[31;1merror:\u001b[0m builder for '/nix/store/chomp.drv' failed with exit code 101;\n       last 25 log lines:\n       > error[E0583]: file not found for module `video`\n       > error: could not compile `chomp` due to 1 previous error\n       For full logs, run:\n               nix log /nix/store/chomp.drv"}
@nix {"action":"msg","level":0,"raw_msg":"error: 2 dependencies of derivation '/nix/store/home-manager.drv' failed to build"}
@nix {"action":"msg","level":0,"raw_msg":"error: 1 dependencies of derivation '/nix/store/nixos-system-odin.drv' failed to build"}"#;
    assert_eq!(
        nix_error_message(stderr).as_deref(),
        Some(
            "error: builder for '/nix/store/chomp.drv' failed with exit code 101;\n       last 25 log lines:\n       > error[E0583]: file not found for module `video`\n       > error: could not compile `chomp` due to 1 previous error\n       For full logs, run:\n               nix log /nix/store/chomp.drv"
        )
    );
    assert_eq!(
        strip_ansi("Resolving package\n\u{1b}[1;31m✗\u{1b}[0m failed"),
        "Resolving package\n✗ failed"
    );
}

#[test]
fn extracts_failed_derivations_but_not_dependents() {
    assert_eq!(
        failed_derivations(
            "error: builder for '/nix/store/a-chomp.drv' failed with exit code 101;\n       last 25 log lines:\n       > builder for 'x' failed"
        ),
        ["/nix/store/a-chomp.drv"]
    );
    assert!(
        failed_derivations(
            "error: 2 dependencies of derivation '/nix/store/b-home.drv' failed to build"
        )
        .is_empty()
    );
    assert_eq!(
        failed_derivations(
            "error: Cannot build '/nix/store/c-molt-0.1.0.drv'.\n       Reason: builder failed with exit code 1.\n       Output paths:\n         /nix/store/c-molt-0.1.0"
        ),
        ["/nix/store/c-molt-0.1.0.drv"]
    );
    let dependent =
        "error: Cannot build '/nix/store/d-system.drv'.\n       Reason: 1 dependency failed.";
    assert!(failed_derivations(dependent).is_empty());
    assert!(is_dependency_failure(dependent));
    assert_eq!(
        failed_derivations(
            "error: hash mismatch in fixed-output derivation '/nix/store/e-src.drv':\n  specified: sha256-A\n     got:    sha256-B"
        ),
        ["/nix/store/e-src.drv"]
    );
}
