pub(crate) fn page_length(page_size: u32) -> usize {
    usize::try_from(page_size).unwrap_or(usize::MAX)
}

pub(crate) fn trim_to_page<T>(mut rows: Vec<T>, page_size: usize) -> (Vec<T>, bool) {
    let has_more = rows.len() > page_size;
    if has_more {
        rows.pop();
    }
    (rows, has_more)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extra_row_is_popped_and_reported() {
        assert_eq!(trim_to_page(vec![1, 2, 3], 2), (vec![1, 2], true));
    }

    #[test]
    fn exact_page_has_no_more() {
        assert_eq!(trim_to_page(vec![1, 2], 2), (vec![1, 2], false));
    }

    #[test]
    fn short_page_has_no_more() {
        assert_eq!(trim_to_page(Vec::<u8>::new(), 2), (Vec::new(), false));
    }
}
