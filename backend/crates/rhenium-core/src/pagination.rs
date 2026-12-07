use serde::{Deserialize, Serialize};
use ts_rs::TS;
use utoipa::ToSchema;

use crate::{AppError, AppResult, ErrorCode};

pub const DEFAULT_PAGE: u32 = 1;
pub const DEFAULT_PAGE_SIZE: u32 = 20;
pub const MAX_PAGE_SIZE: u32 = 100;
pub const MIN_CURSOR_PAGE_SIZE: u32 = 10;
pub const DEFAULT_CURSOR_PAGE_SIZE: u32 = 20;
pub const MAX_CURSOR_PAGE_SIZE: u32 = 50;
pub const MAX_SEARCH_LENGTH: usize = 100;

#[derive(Debug, Clone, Copy, Serialize, Deserialize, ToSchema, TS)]
#[serde(default)]
pub struct PageQuery {
    pub page: u32,
    pub page_size: u32,
}

impl Default for PageQuery {
    fn default() -> Self {
        Self {
            page: DEFAULT_PAGE,
            page_size: DEFAULT_PAGE_SIZE,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NormalizedPage {
    pub page: u32,
    pub page_size: u32,
    pub limit: i64,
    pub offset: i64,
}

impl PageQuery {
    pub fn validate(self) -> AppResult<NormalizedPage> {
        if self.page == 0 {
            return Err(AppError::biz(
                ErrorCode::BadRequest,
                "page must be greater than zero",
            ));
        }
        if self.page_size == 0 || self.page_size > MAX_PAGE_SIZE {
            return Err(AppError::biz(
                ErrorCode::BadRequest,
                "page_size must be between 1 and 100",
            ));
        }
        let offset = self
            .page
            .checked_sub(1)
            .and_then(|page| page.checked_mul(self.page_size))
            .map(i64::from)
            .ok_or_else(|| AppError::biz(ErrorCode::BadRequest, "page offset is too large"))?;
        Ok(NormalizedPage {
            page: self.page,
            page_size: self.page_size,
            limit: i64::from(self.page_size),
            offset,
        })
    }
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, ToSchema, TS)]
#[serde(default)]
pub struct CursorPageQuery {
    pub cursor: Option<i64>,
    pub size: u32,
}

impl Default for CursorPageQuery {
    fn default() -> Self {
        Self {
            cursor: None,
            size: DEFAULT_CURSOR_PAGE_SIZE,
        }
    }
}

impl CursorPageQuery {
    pub fn validate(self) -> AppResult<Self> {
        if self.cursor.is_some_and(|cursor| cursor <= 0) {
            return Err(AppError::biz(
                ErrorCode::BadRequest,
                "cursor must be a positive integer",
            ));
        }
        if !(MIN_CURSOR_PAGE_SIZE..=MAX_CURSOR_PAGE_SIZE).contains(&self.size) {
            return Err(AppError::biz(
                ErrorCode::BadRequest,
                "cursor page size must be between 10 and 50",
            ));
        }
        Ok(self)
    }

    pub fn fetch_limit(self) -> AppResult<i64> {
        let validated = self.validate()?;
        Ok(i64::from(validated.size) + 1)
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema, TS)]
pub struct CursorPageData<T> {
    pub items: Vec<T>,
    pub has_more: bool,
    pub next_cursor: Option<i64>,
}

impl<T> CursorPageData<T> {
    pub fn from_fetched(mut rows: Vec<T>, size: u32, cursor_of: impl Fn(&T) -> i64) -> Self {
        let has_more = rows.len() > size as usize;
        if has_more {
            rows.truncate(size as usize);
        }
        let next_cursor = has_more.then(|| rows.last().map(cursor_of)).flatten();
        Self {
            items: rows,
            has_more,
            next_cursor,
        }
    }
}

pub fn normalize_search_keyword(raw: Option<&str>) -> AppResult<Option<String>> {
    let Some(keyword) = raw.map(str::trim).filter(|keyword| !keyword.is_empty()) else {
        return Ok(None);
    };
    if keyword.contains('\0') {
        return Err(AppError::biz(
            ErrorCode::BadRequest,
            "search keyword cannot contain NUL",
        ));
    }
    if keyword.chars().count() > MAX_SEARCH_LENGTH {
        return Err(AppError::biz(
            ErrorCode::BadRequest,
            "search keyword exceeds 100 characters",
        ));
    }
    Ok(Some(keyword.to_owned()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn page_defaults_validate_and_reject_invalid_or_overflowing_values() {
        let defaults = PageQuery::default();
        assert_eq!((defaults.page, defaults.page_size), (1, 20));
        assert!(matches!(defaults.validate(), Ok(page) if (page.limit, page.offset) == (20, 0)));
        let decoded: PageQuery =
            serde_json::from_str("{}").expect("pagination defaults deserialize");
        assert_eq!((decoded.page, decoded.page_size), (1, 20));
        assert!(PageQuery {
            page: 0,
            page_size: 20
        }
        .validate()
        .is_err());
        assert!(PageQuery {
            page: 1,
            page_size: 0
        }
        .validate()
        .is_err());
        assert!(PageQuery {
            page: 1,
            page_size: 101
        }
        .validate()
        .is_err());
        assert!(PageQuery {
            page: u32::MAX,
            page_size: 100
        }
        .validate()
        .is_err());
    }

    #[test]
    fn cursor_query_validates_bounds_and_cursor() {
        assert!(matches!(CursorPageQuery::default().fetch_limit(), Ok(21)));
        let decoded: CursorPageQuery =
            serde_json::from_str("{}").expect("cursor defaults deserialize");
        assert_eq!((decoded.cursor, decoded.size), (None, 20));
        for size in [9, 51] {
            assert!(CursorPageQuery { cursor: None, size }.validate().is_err());
        }
        for size in [10, 50] {
            assert!(CursorPageQuery { cursor: None, size }.validate().is_ok());
        }
        for cursor in [0, -5] {
            assert!(CursorPageQuery {
                cursor: Some(cursor),
                size: 20
            }
            .validate()
            .is_err());
        }
        assert!(CursorPageQuery {
            cursor: Some(42),
            size: 20
        }
        .validate()
        .is_ok());
    }

    #[test]
    fn cursor_data_truncates_extra_row_and_handles_short_or_empty_results() {
        let full = CursorPageData::from_fetched(vec![1, 2, 3], 2, |row| *row);
        assert_eq!(full.items, vec![1, 2]);
        assert!(full.has_more);
        assert_eq!(full.next_cursor, Some(2));
        let short = CursorPageData::from_fetched(vec![1, 2], 2, |row| *row);
        assert!(!short.has_more);
        assert_eq!(short.next_cursor, None);
        let empty = CursorPageData::<i64>::from_fetched(Vec::new(), 2, |row| *row);
        assert!(empty.items.is_empty());
        assert!(!empty.has_more);
        assert_eq!(empty.next_cursor, None);
    }

    #[test]
    fn search_keyword_is_trimmed_and_bounded_by_unicode_characters() {
        assert_eq!(normalize_search_keyword(None).ok(), Some(None));
        assert_eq!(normalize_search_keyword(Some("  \t ")).ok(), Some(None));
        assert_eq!(
            normalize_search_keyword(Some("  query  ")).ok(),
            Some(Some("query".to_owned()))
        );
        assert!(normalize_search_keyword(Some(&"中".repeat(100))).is_ok());
        assert!(normalize_search_keyword(Some(&"x".repeat(101))).is_err());
        assert!(normalize_search_keyword(Some("bad\0value")).is_err());
    }
}
