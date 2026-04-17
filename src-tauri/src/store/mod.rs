pub mod archive;
pub mod db;

use crate::accounts::AccountScope;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MessageSummary {
    pub id: String,
    pub account_id: i64,
    pub subject: String,
    pub from: String,
    pub snippet: String,
    pub tldr: Option<String>,
    pub label: String,
    pub received_at: String,
}

pub fn list_messages(scope: &AccountScope, label: &str) -> anyhow::Result<Vec<MessageSummary>> {
    let (acct_filter, acct_params) = scope.sql_filter();
    let sql = format!(
        "SELECT id, account_id, subject, from_addr, snippet, tldr, label, received_at
         FROM messages
         WHERE {acct_filter} AND label = ?{p}
         ORDER BY received_at DESC
         LIMIT 200",
        p = acct_params.len() + 1,
    );
    db::with_conn(|conn| {
        let mut stmt = conn.prepare(&sql)?;
        let mut params: Vec<Box<dyn rusqlite::ToSql>> = acct_params
            .into_iter()
            .map(|v| Box::new(v) as Box<dyn rusqlite::ToSql>)
            .collect();
        params.push(Box::new(label.to_string()));
        let param_refs: Vec<&dyn rusqlite::ToSql> = params.iter().map(|b| b.as_ref()).collect();
        let rows = stmt
            .query_map(param_refs.as_slice(), |row| {
                Ok(MessageSummary {
                    id: row.get(0)?,
                    account_id: row.get(1)?,
                    subject: row.get(2)?,
                    from: row.get(3)?,
                    snippet: row.get(4)?,
                    tldr: row.get(5)?,
                    label: row.get(6)?,
                    received_at: row.get(7)?,
                })
            })?
            .collect::<Result<Vec<_>, _>>()?;
        Ok(rows)
    })
}
