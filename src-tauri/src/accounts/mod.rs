pub mod keystore;

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Account {
    pub id: i64,
    pub email: String,
    pub display_name: Option<String>,
    pub history_id: Option<String>,
    pub added_at: String,
    pub last_synced_at: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "kind", content = "value", rename_all = "snake_case")]
pub enum AccountScope {
    All,
    One(i64),
}

impl AccountScope {
    pub fn sql_filter(&self) -> (&'static str, Vec<i64>) {
        match self {
            AccountScope::All => ("1=1", vec![]),
            AccountScope::One(id) => ("account_id = ?1", vec![*id]),
        }
    }
}

pub fn list() -> anyhow::Result<Vec<Account>> {
    crate::store::db::with_conn(|conn| {
        let mut stmt = conn.prepare(
            "SELECT id, email, display_name, history_id, added_at, last_synced_at
             FROM accounts ORDER BY added_at ASC",
        )?;
        let rows = stmt
            .query_map([], |row| {
                Ok(Account {
                    id: row.get(0)?,
                    email: row.get(1)?,
                    display_name: row.get(2)?,
                    history_id: row.get(3)?,
                    added_at: row.get(4)?,
                    last_synced_at: row.get(5)?,
                })
            })?
            .collect::<Result<Vec<_>, _>>()?;
        Ok(rows)
    })
}

pub async fn remove(email: &str) -> anyhow::Result<()> {
    keystore::delete_token(email)?;
    crate::store::db::with_conn(|conn| {
        conn.execute("DELETE FROM accounts WHERE email = ?1", [email])?;
        Ok(())
    })
}
