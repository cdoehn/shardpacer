//! Automatic sessions are decided on the selected worker, after assigning
//! each test separately. One batch has exactly one snapshot and program.
use super::{Item, OptionalExtension, Pick, Result, params};
use crate::transfer::BundleLimits;

/// None is a boundary, not a zero-cost item. Never look beyond the first
/// incompatible item or wait for more tests to arrive.
pub(super) fn prefix(
    rows: impl Iterator<Item = usize>,
    limits: BundleLimits,
    duration: impl Fn(usize) -> Option<u64>,
) -> Vec<usize> {
    let mut budget = limits.nanos;
    let mut selected = Vec::new();
    for row in rows.take(limits.tests as usize) {
        let next = duration(row).and_then(|n| budget.checked_sub(u128::from(n)));
        if next.is_none() && !selected.is_empty() {
            break;
        }
        selected.push(row);
        let Some(left) = next else {
            break;
        };
        budget = left;
    }
    selected
}

impl Pick {
    /// The caller commits this with the slot's learning claims. If a member
    /// changed, dropping the transaction restores the entire original queue.
    pub(in crate::scheduler) fn reserve(
        &self,
        db: &rusqlite::Transaction<'_>,
        batch: &str,
    ) -> Result<Option<(Vec<Item>, bool)>> {
        let Some((raw, retry)) = db
            .prepare_cached(
                "SELECT u.items,t.unit_no IS NOT NULL FROM prepared_units u
            LEFT JOIN pytest_retries t USING(batch_id,unit_no)
            WHERE u.batch_id=? AND u.unit_no=? AND u.state='ready'",
            )?
            .query_row(params![batch, self.unit], |r| {
                Ok((r.get::<_, String>(0)?, r.get::<_, bool>(1)?))
            })
            .optional()?
        else {
            return Ok(None);
        };
        let mut items: Vec<Item> = serde_json::from_str(&raw)?;
        if self.additional.is_empty() {
            db.prepare_cached("UPDATE prepared_units SET state='dispatching' WHERE batch_id=? AND unit_no=? AND state='ready'")?
                .execute(params![batch,self.unit])?;
        } else {
            if retry || items.len() != 1 {
                return Ok(None);
            }
            let mut take = db.prepare_cached(
                "DELETE FROM prepared_units WHERE batch_id=?1 AND unit_no=?2 AND state='ready'
                AND NOT EXISTS(SELECT 1 FROM pytest_retries WHERE batch_id=?1 AND unit_no=?2)
                RETURNING items",
            )?;
            for &unit in &self.additional {
                let Some(raw) = take
                    .query_row(params![batch, unit], |r| r.get::<_, String>(0))
                    .optional()?
                else {
                    return Ok(None);
                };
                let [item] = serde_json::from_str::<[Item; 1]>(&raw)?;
                items.push(item);
            }
            db.prepare_cached("UPDATE prepared_units SET items=?,state='dispatching' WHERE batch_id=? AND unit_no=?")?
                .execute(params![serde_json::to_string(&items)?,batch,self.unit])?;
            db.prepare_cached("INSERT INTO optional_sessions VALUES(?,?)")?
                .execute(params![batch, self.unit])?;
        }
        Ok(Some((items, retry)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn exact_target_and_disable() {
        for (tests, n) in [(1000, 300), (1, 1)] {
            let result = prefix(
                0..1000,
                BundleLimits {
                    tests,
                    nanos: 30_000_000_000,
                },
                |_| Some(100_000_000),
            );
            assert_eq!(result, (0..n).collect::<Vec<_>>());
        }
    }
}
