use mailstore_core::{Page as CorePage, PageRequest as CorePageRequest};
use serde::{Deserialize, Serialize};
use specta::Type;

use super::dto::Nullable;

#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct PageRequest<K> {
    pub after: Nullable<K>,
    pub limit: Nullable<u32>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct Page<T, K> {
    pub items: Vec<T>,
    pub next: Nullable<K>,
}

impl<K> From<PageRequest<K>> for CorePageRequest<K> {
    fn from(request: PageRequest<K>) -> Self {
        Self {
            after: request.after,
            limit: request.limit,
        }
    }
}

impl<T, K> From<CorePage<T, K>> for Page<T, K> {
    fn from(page: CorePage<T, K>) -> Self {
        Self {
            items: page.items,
            next: page.next,
        }
    }
}

#[cfg(test)]
mod tests {
    use specta::Types;
    use specta_typescript::Typescript;

    use super::{Page, PageRequest};

    #[test]
    fn generic_paging_types_render_to_typescript() {
        let types = Types::default()
            .register::<PageRequest<u32>>()
            .register::<Page<String, u32>>();

        let rendered = Typescript::default()
            .export(&types, specta_serde::Format)
            .unwrap();

        assert!(rendered.contains("PageRequest"));
        assert!(rendered.contains("Page"));
        assert!(rendered.contains("next"));
    }

    #[test]
    fn page_request_and_page_convert_to_and_from_core() {
        let request = PageRequest {
            after: Some(7_u32),
            limit: Some(20),
        };
        let core_request = mailstore_core::PageRequest::from(request);
        assert_eq!(core_request.after, Some(7));
        assert_eq!(core_request.limit, Some(20));

        let page = Page::from(mailstore_core::Page {
            items: vec!["a"],
            next: Some(1_u32),
        });
        assert_eq!(page.items, vec!["a"]);
        assert_eq!(page.next, Some(1));
    }
}
