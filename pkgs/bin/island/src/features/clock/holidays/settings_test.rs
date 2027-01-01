use super::*;

fn parse(text: &str) -> Result<Settings, String> {
    let settings: Settings = toml::from_str(text).map_err(|error| error.to_string())?;
    settings.check().map(|()| settings)
}

#[test]
fn reads_everything() {
    let settings = parse(
        r#"
        enable = true
        language = "english"
        color_date = false
        allow_adding = false
        [[countries]]
        country = "SE"
        categories = ["public", "de_facto"]
        color = "red"
        [[countries]]
        country = "DE"
        region = "BY"
        "#,
    )
    .unwrap();
    assert_eq!(settings.language, Some(Language::English));
    assert_eq!(settings.countries[0].color, Some(colors::Name("red")));
    assert_eq!(settings.color_date, Some(false));
    assert_eq!(settings.allow_adding, Some(false));
    assert_eq!(settings.countries[1].region.as_deref(), Some("BY"));
    assert_eq!(settings.countries[1].color, None);
}

#[test]
fn refuses_what_cannot_work() {
    for text in [
        "language = \"klingon\"",
        "[[countries]]\ncountry = \"ZZ\"",
        "[[countries]]\ncountry = \"SE\"\nregion = \"BY\"",
        "[[countries]]\ncountry = \"SE\"\ncategories = [\"school\"]",
        "[[countries]]\ncountry = \"SE\"\ncolor = \"beige\"",
        "[[countries]]\ncountry = \"SE\"\n[[countries]]\ncountry = \"se\"",
        "[[countries]]\nname = \"Sweden\"",
    ] {
        assert!(parse(text).is_err(), "{text}");
    }
}
