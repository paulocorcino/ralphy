use super::{BODY, SUMMARY};

#[test]
fn the_notice_names_the_appindicator_extension() {
    assert_eq!(SUMMARY, "Ralphy is running");
    assert!(BODY.contains("AppIndicator extension"), "{BODY}");
    assert!(BODY.contains("ralphy daemon stop"), "{BODY}");
    for text in [SUMMARY, BODY] {
        assert!(!text.contains("ADR"), "{text}");
        assert!(!text.contains('#'), "{text}");
    }
}
