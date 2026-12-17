use super::{AgentReply, agent, cache_space};
use crate::clean::{Items, Kind, Scope};
use crate::domain::{Start, digest};
use crate::{Error, Result};
use rusqlite::{Connection, OptionalExtension, params};
use std::collections::BTreeSet;
use std::path::Path;

pub(super) const SCHEMA:&str="
CREATE TABLE IF NOT EXISTS clean_receipts(id TEXT PRIMARY KEY,binding TEXT NOT NULL,counts TEXT NOT NULL);
CREATE TABLE IF NOT EXISTS clean_grants(attempt TEXT PRIMARY KEY);";

fn protected(db: &Connection, id: &str) -> Result<bool> {
    Ok(db.query_row(
        "SELECT EXISTS(SELECT 1 FROM jobs WHERE attempt=?1 AND phase!='released')
        OR EXISTS(SELECT 1 FROM optional_offers WHERE attempt=?1)
        OR EXISTS(SELECT 1 FROM jobs j JOIN jobs k ON k.attempt=coalesce(j.leader,j.attempt)
            WHERE j.attempt=?1 AND k.phase!='released')",
        [id],
        |r| r.get(0),
    )?)
}
pub(super) fn inspect(
    root: &Path,
    db: &Connection,
    s: &Scope,
    mut items: Items,
) -> Result<AgentReply> {
    s.validate()?;
    let mut count = 0;
    if matches!(s.kind, Kind::Cache | Kind::Reset) {
        count += cache_space::clean_inventory(root, db, s, &mut items)?;
    }
    let blocked: BTreeSet<_> = items.blocked.iter().collect();
    let attempts = if s.kind == Kind::Reset {
        db.prepare("SELECT attempt FROM jobs ORDER BY attempt")?
            .query_map([], |row| row.get::<_, String>(0))?
            .collect::<rusqlite::Result<Vec<_>>>()?
    } else {
        std::mem::take(&mut items.attempts)
    };
    items.attempts.clear();
    for id in attempts {
        let grant: Option<String> = db
            .query_row("SELECT grant FROM jobs WHERE attempt=?", [&id], |r| {
                r.get(0)
            })
            .optional()?;
        if let Some(raw) = grant {
            let start: Start = serde_json::from_str(&raw)?;
            if s.kind == Kind::Cache && !agent::area(root, &start.key).exists() {
                continue;
            }
            if protected(db, &id)? || blocked.contains(&id) {
                count += 1;
            }
            items.attempts.push(id);
        }
    }
    Ok(AgentReply::CleanInventory {
        items,
        protected: count,
    })
}
pub(super) fn apply(
    root: &Path,
    db: &mut Connection,
    order: String,
    kind: Kind,
    items: Items,
    blocked: Vec<String>,
) -> Result<AgentReply> {
    if order.len() != 32 || !order.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err(Error::Invalid("invalid cleanup order".into()));
    }
    let binding = digest(&serde_json::to_vec(&(kind, &items))?);
    let tx = db.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
    if let Some((prior, counts)) = tx
        .query_row(
            "SELECT binding,counts FROM clean_receipts WHERE id=?",
            [&order],
            |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)),
        )
        .optional()?
    {
        if prior != binding {
            return Err(Error::Conflict("cleanup receipt selection mismatch".into()));
        }
        return Ok(AgentReply::Cleaned {
            order,
            counts: serde_json::from_str(&counts)?,
        });
    }
    if kind==Kind::Reset && tx.query_row("SELECT EXISTS(SELECT 1 FROM jobs WHERE phase!='released') OR EXISTS(SELECT 1 FROM discoveries)
        OR EXISTS(SELECT 1 FROM optional_offers) OR EXISTS(SELECT 1 FROM cache_reservations)",[],|r|r.get::<_,bool>(0))? {
        return Err(Error::Conflict("runner still has active obligations".into()));
    }
    let tx = if kind == Kind::Database {
        if items != Items::default() {
            return Err(Error::Invalid(
                "unexpected database cleanup selection".into(),
            ));
        }
        tx.commit()?;
        crate::storage::maintenance::compact_runner(db)?;
        db.transaction()?
    } else {
        tx
    };
    let mut counts = cache_space::clean_frozen(root, &tx, &items)?;
    let blocked: BTreeSet<_> = blocked.into_iter().chain(items.blocked).collect();
    for id in &items.attempts {
        if protected(&tx, id)? || blocked.contains(id) {
            counts.protected += 1;
            continue;
        }
        if let Some(raw) = tx
            .query_row("SELECT grant FROM jobs WHERE attempt=?", [id], |r| {
                r.get::<_, String>(0)
            })
            .optional()?
        {
            let start: Start = serde_json::from_str(&raw)?;
            let dir = agent::area(root, &start.key);
            if dir.exists() {
                super::sandbox::remove_tree(&dir)?;
            }
            if kind != Kind::Cache {
                tx.execute("INSERT OR IGNORE INTO clean_grants VALUES(?)", [id])?;
                tx.execute("DELETE FROM jobs WHERE attempt=?", [id])?;
                tx.execute("DELETE FROM session_omissions WHERE attempt=?", [id])?;
                tx.execute("DELETE FROM abort_requests WHERE attempt=?", [id])?;
                tx.execute("DELETE FROM session_env WHERE leader=?", [id])?;
                tx.execute("DELETE FROM trace_sessions WHERE leader=?", [id])?;
            }
        }
        counts.removed += 1;
    }
    if kind == Kind::Reset {
        if counts.protected > 0 {
            return Err(Error::Conflict("runner inventory still in use".into()));
        }
        tx.execute_batch("DELETE FROM settings; INSERT INTO settings VALUES(1,0); DELETE FROM claimed_blocks;
            DELETE FROM cache_cancelled_offers; DELETE FROM source_cache_counts; DELETE FROM source_cache_bytes;
            DROP TABLE IF EXISTS snapshot_bytecode_stats; DELETE FROM trace_buffer_receipts; DELETE FROM trace_policy; DELETE FROM trace_windows; DELETE FROM trace_sessions;
            DELETE FROM fenced_collections; DELETE FROM cleanup_order; DELETE FROM revoked; DELETE FROM clean_receipts;")?;
    }
    if matches!(kind, Kind::Tests | Kind::Reset) {
        crate::storage::maintenance::sweep_runner(&tx)?;
    }
    tx.execute(
        "INSERT INTO clean_receipts VALUES(?,?,?)",
        params![order, binding, serde_json::to_string(&counts)?],
    )?;
    tx.commit()?;
    Ok(AgentReply::Cleaned { order, counts })
}
