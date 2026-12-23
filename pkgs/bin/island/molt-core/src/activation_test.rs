use super::*;

#[test]
fn validates_service_responses() {
    assert_eq!(parse_service_response(br#"{"status":"ok"}"#), Ok(None));
    assert_eq!(
        parse_service_response(br#"{"status":"ok","output":"impact"}"#),
        Ok(Some("impact".to_owned()))
    );
    assert_eq!(
        parse_service_response(b""),
        Err("Molt activation service closed without a response".to_owned())
    );
    assert!(parse_service_response(b"unexpected").is_err());
    assert!(parse_service_response(br#"{"status":"error","message":""}"#).is_err());
}
