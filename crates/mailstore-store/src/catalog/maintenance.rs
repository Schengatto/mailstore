use rusqlite::Row;
use rusqlite::types::ValueRef;

use super::Catalog;
use super::migrations::catalog_error;
use crate::error::StoreError;

#[cfg(test)]
mod tests;

const MAX_REPORTED_PROBLEMS: u32 = 100;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CatalogCounts {
    pub accounts: u64,
    pub folders: u64,
    pub messages: u64,
    pub placements: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct IntegrityOutcome {
    pub problems: u32,
}

fn row_count(row: &Row<'_>, index: usize) -> rusqlite::Result<u64> {
    row.get::<_, i64>(index).map(i64::unsigned_abs)
}

impl Catalog<'_> {
    pub fn counts(&self) -> Result<CatalogCounts, StoreError> {
        self.connection()
            .query_row(
                "SELECT (SELECT count(*) FROM accounts), (SELECT count(*) FROM folders), \
                        (SELECT count(*) FROM messages), (SELECT count(*) FROM placements)",
                [],
                |row| {
                    Ok(CatalogCounts {
                        accounts: row_count(row, 0)?,
                        folders: row_count(row, 1)?,
                        messages: row_count(row, 2)?,
                        placements: row_count(row, 3)?,
                    })
                },
            )
            .map_err(catalog_error)
    }

    pub fn check_integrity(&self, encrypted: bool) -> Result<IntegrityOutcome, StoreError> {
        let mut problems = self.count_problems("PRAGMA integrity_check")?;
        if encrypted && problems < MAX_REPORTED_PROBLEMS {
            problems += self.count_problems("PRAGMA cipher_integrity_check")?;
        }
        Ok(IntegrityOutcome {
            problems: problems.min(MAX_REPORTED_PROBLEMS),
        })
    }

    pub fn vacuum(&self) -> Result<(), StoreError> {
        self.connection()
            .execute_batch("VACUUM")
            .map_err(catalog_error)
    }

    fn count_problems(&self, pragma: &str) -> Result<u32, StoreError> {
        let mut statement = self.connection().prepare(pragma).map_err(catalog_error)?;
        let verdicts = statement
            .query_map([], |row| {
                Ok(!matches!(row.get_ref(0)?, ValueRef::Text(b"ok")))
            })
            .map_err(catalog_error)?;
        let mut problems = 0;
        for is_problem in verdicts {
            problems += u32::from(is_problem.map_err(catalog_error)?);
            if problems >= MAX_REPORTED_PROBLEMS {
                break;
            }
        }
        Ok(problems)
    }
}
