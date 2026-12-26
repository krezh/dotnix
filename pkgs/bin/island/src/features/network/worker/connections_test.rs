#[test]
fn a_join_logs_the_network_but_never_its_password() {
    let request =
        crate::features::network::runtime::Request::Join("home".to_owned(), "hunter2".into());
    let logged = format!("{request:?}");
    assert!(logged.contains("home"));
    assert!(!logged.contains("hunter2"));
}
