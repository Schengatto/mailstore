use mailstore_core::{
    CoreError, DEFAULT_PAGE_LIMIT, InputField, MAX_PAGE_LIMIT, Page, PageRequest, page_limit,
};

#[test]
fn missing_limit_uses_default_of_fifty() {
    assert_eq!(DEFAULT_PAGE_LIMIT, 50);
    assert_eq!(page_limit(None).unwrap(), 50);
}

#[test]
fn zero_is_rejected() {
    assert!(matches!(
        page_limit(Some(0)),
        Err(CoreError::InvalidInput(InputField::PageLimit))
    ));
}

#[test]
fn above_maximum_is_rejected() {
    assert_eq!(MAX_PAGE_LIMIT, 200);
    assert!(matches!(
        page_limit(Some(201)),
        Err(CoreError::InvalidInput(InputField::PageLimit))
    ));
    assert!(matches!(
        page_limit(Some(u32::MAX)),
        Err(CoreError::InvalidInput(InputField::PageLimit))
    ));
}

#[test]
fn bounds_are_accepted() {
    assert_eq!(page_limit(Some(1)).unwrap(), 1);
    assert_eq!(page_limit(Some(200)).unwrap(), 200);
}

#[test]
fn request_and_page_carry_typed_cursors() {
    let request = PageRequest {
        after: Some(7_i64),
        limit: Some(10),
    };
    let page = Page {
        items: vec!["a", "b"],
        next: request.after,
    };
    assert_eq!(page.next, Some(7));
    assert_eq!(page.items.len(), 2);
}
