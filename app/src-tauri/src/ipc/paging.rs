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

impl<K> PageRequest<K> {
    pub fn into_core<J: From<K>>(self) -> CorePageRequest<J> {
        CorePageRequest {
            after: self.after.map(J::from),
            limit: self.limit,
        }
    }
}

impl<T, K> Page<T, K> {
    pub fn from_core<U, J>(page: CorePage<U, J>) -> Self
    where
        T: From<U>,
        K: From<J>,
    {
        Self {
            items: page.items.into_iter().map(T::from).collect(),
            next: page.next.map(K::from),
        }
    }
}

#[cfg(test)]
mod tests {
    use specta::Types;
    use specta_typescript::Typescript;

    use super::{Page, PageRequest};
    use crate::ipc::dto::{MessageCursor, MessageSummary, SearchCursor};

    #[test]
    fn generic_paging_types_render_to_typescript() {
        let types = Types::default()
            .register::<PageRequest<u32>>()
            .register::<Page<String, u32>>()
            .register::<PageRequest<MessageCursor>>()
            .register::<Page<MessageSummary, SearchCursor>>();

        let rendered = Typescript::default()
            .export(&types, specta_serde::Format)
            .unwrap();

        assert!(rendered.contains("PageRequest"));
        assert!(rendered.contains("Page"));
        assert!(rendered.contains("next"));
        assert!(!rendered.contains("bigint"));
    }

    #[test]
    fn page_request_and_page_convert_to_and_from_core() {
        let request = PageRequest {
            after: Some(7_u32),
            limit: Some(20),
        };
        let core_request = request.into_core::<u64>();
        assert_eq!(core_request.after, Some(7));
        assert_eq!(core_request.limit, Some(20));

        let page = Page::<String, u32>::from_core(mailstore_core::Page {
            items: vec!["a"],
            next: Some(1_u8),
        });
        assert_eq!(page.items, vec!["a".to_owned()]);
        assert_eq!(page.next, Some(1));
    }
}
