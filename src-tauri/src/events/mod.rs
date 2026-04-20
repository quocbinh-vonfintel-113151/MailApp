pub mod amazon;
pub mod extract;
pub mod llm;

use crate::accounts::AccountScope;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EventKind {
    Ticket,
    AmazonPending,
    AmazonArriving,
    AmazonDelivered,
    Appointment,
    BillDue,
    Dinner,
    Hangout,
    Other,
}

impl EventKind {
    pub fn as_str(&self) -> &'static str {
        match self {
            EventKind::Ticket => "ticket",
            EventKind::AmazonPending => "amazon_pending",
            EventKind::AmazonArriving => "amazon_arriving",
            EventKind::AmazonDelivered => "amazon_delivered",
            EventKind::Appointment => "appointment",
            EventKind::BillDue => "bill_due",
            EventKind::Dinner => "dinner",
            EventKind::Hangout => "hangout",
            EventKind::Other => "other",
        }
    }

    pub fn from_str(s: &str) -> Self {
        match s {
            "ticket" => EventKind::Ticket,
            "amazon_pending" => EventKind::AmazonPending,
            "amazon_arriving" => EventKind::AmazonArriving,
            "amazon_delivered" => EventKind::AmazonDelivered,
            "appointment" => EventKind::Appointment,
            "bill_due" => EventKind::BillDue,
            "dinner" => EventKind::Dinner,
            "hangout" => EventKind::Hangout,
            _ => EventKind::Other,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Event {
    pub id: i64,
    pub account_id: i64,
    pub source_msg_id: String,
    pub kind: EventKind,
    pub date: String,
    pub end_date: Option<String>,
    pub title: String,
    pub location: Option<String>,
    pub description: Option<String>,
    pub status: Option<String>,
}

pub fn list_for_month(
    scope: &AccountScope,
    year: i32,
    month: u32,
) -> anyhow::Result<Vec<Event>> {
    let start = format!("{:04}-{:02}-01", year, month);
    let end = {
        let (ny, nm) = if month == 12 { (year + 1, 1) } else { (year, month + 1) };
        format!("{:04}-{:02}-01", ny, nm)
    };
    let (acct_filter, acct_params) = scope.sql_filter();
    let sql = format!(
        "SELECT id, account_id, source_msg_id, kind, date, end_date, title,
                location, description, status
         FROM events
         WHERE {acct_filter} AND date >= ?{a} AND date < ?{b}
         ORDER BY date ASC",
        a = acct_params.len() + 1,
        b = acct_params.len() + 2,
    );
    crate::store::db::with_conn(|conn| {
        let mut stmt = conn.prepare(&sql)?;
        let mut params: Vec<Box<dyn rusqlite::ToSql>> = acct_params
            .into_iter()
            .map(|v| Box::new(v) as Box<dyn rusqlite::ToSql>)
            .collect();
        params.push(Box::new(start));
        params.push(Box::new(end));
        let param_refs: Vec<&dyn rusqlite::ToSql> = params.iter().map(|b| b.as_ref()).collect();
        let rows = stmt
            .query_map(param_refs.as_slice(), |row| {
                let kind: String = row.get(3)?;
                Ok(Event {
                    id: row.get(0)?,
                    account_id: row.get(1)?,
                    source_msg_id: row.get(2)?,
                    kind: EventKind::from_str(&kind),
                    date: row.get(4)?,
                    end_date: row.get(5)?,
                    title: row.get(6)?,
                    location: row.get(7)?,
                    description: row.get(8)?,
                    status: row.get(9)?,
                })
            })?
            .collect::<Result<Vec<_>, _>>()?;
        Ok(rows)
    })
}
