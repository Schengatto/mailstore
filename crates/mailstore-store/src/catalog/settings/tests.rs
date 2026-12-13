use crate::catalog::writes::tests::new_catalog;

#[test]
fn absent_setting_reads_as_none() {
    let (_root, catalog) = new_catalog();
    assert_eq!(catalog.get_setting("theme").unwrap(), None);
}

#[test]
fn put_setting_inserts_then_overwrites() {
    let (_root, catalog) = new_catalog();

    catalog.put_setting("theme", "dark").unwrap();
    assert_eq!(
        catalog.get_setting("theme").unwrap().as_deref(),
        Some("dark")
    );

    catalog.put_setting("theme", "light").unwrap();
    assert_eq!(
        catalog.get_setting("theme").unwrap().as_deref(),
        Some("light")
    );
}

#[test]
fn settings_are_independent_per_key() {
    let (_root, catalog) = new_catalog();
    catalog.put_setting("a", "1").unwrap();
    catalog.put_setting("b", "2").unwrap();
    assert_eq!(catalog.get_setting("a").unwrap().as_deref(), Some("1"));
    assert_eq!(catalog.get_setting("b").unwrap().as_deref(), Some("2"));
}
