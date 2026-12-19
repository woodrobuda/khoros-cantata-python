//! Local SQLite information-retrieval store for synthetic example runs.

use crate::error::Result;
use rusqlite::{params, Connection};
use serde::{Deserialize, Serialize};
use serde_json::Value as Json;
use std::path::Path;

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct RunRecord {
    pub run_id: String,
    pub subject: String,
    pub workflow: String,
    pub workspace: String,
    pub characterization: Json,
    pub objects: Json,
    pub metadata: Json,
}

pub struct IrStore {
    conn: Connection,
}

impl IrStore {
    pub fn open(path: impl AsRef<Path>) -> Result<Self> {
        let conn = Connection::open(path)?;
        conn.execute_batch(
            "CREATE TABLE IF NOT EXISTS runs (
                run_id TEXT PRIMARY KEY,
                subject TEXT NOT NULL,
                workflow TEXT NOT NULL,
                workspace TEXT NOT NULL,
                characterization TEXT NOT NULL,
                objects TEXT NOT NULL,
                metadata TEXT NOT NULL
            );
            CREATE TABLE IF NOT EXISTS objects (
                run_id TEXT NOT NULL,
                label TEXT NOT NULL,
                payload TEXT NOT NULL
            );
            CREATE INDEX IF NOT EXISTS idx_runs_subject ON runs(subject);
            CREATE INDEX IF NOT EXISTS idx_objects_label ON objects(label);",
        )?;
        Ok(Self { conn })
    }

    pub fn insert(&self, rec: &RunRecord) -> Result<()> {
        self.conn.execute(
            "INSERT OR REPLACE INTO runs(run_id, subject, workflow, workspace, characterization, objects, metadata)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
            params![
                rec.run_id,
                rec.subject,
                rec.workflow,
                rec.workspace,
                rec.characterization.to_string(),
                rec.objects.to_string(),
                rec.metadata.to_string()
            ],
        )?;
        self.conn
            .execute("DELETE FROM objects WHERE run_id = ?1", params![rec.run_id])?;
        if let Some(arr) = rec.objects.as_array() {
            for obj in arr {
                let label = obj.get("label").and_then(|v| v.as_str()).unwrap_or("unknown");
                self.conn.execute(
                    "INSERT INTO objects(run_id, label, payload) VALUES (?1, ?2, ?3)",
                    params![rec.run_id, label, obj.to_string()],
                )?;
            }
        }
        Ok(())
    }

    pub fn query(
        &self,
        subject: Option<&str>,
        label: Option<&str>,
        workflow: Option<&str>,
        feature: Option<&str>,
        min_value: Option<f64>,
    ) -> Result<Vec<RunRecord>> {
        let mut sql = String::from(
            "SELECT DISTINCT r.run_id, r.subject, r.workflow, r.workspace, r.characterization, r.objects, r.metadata
             FROM runs r LEFT JOIN objects o ON o.run_id = r.run_id WHERE 1=1",
        );
        let mut args: Vec<String> = Vec::new();
        if let Some(s) = subject {
            sql.push_str(" AND r.subject = ?");
            args.push(s.to_string());
        }
        if let Some(w) = workflow {
            sql.push_str(" AND r.workflow = ?");
            args.push(w.to_string());
        }
        if let Some(l) = label {
            sql.push_str(" AND o.label = ?");
            args.push(l.to_string());
        }
        sql.push_str(" ORDER BY r.run_id");
        let mut stmt = self.conn.prepare(&sql)?;
        let params_ref: Vec<&dyn rusqlite::types::ToSql> = args.iter().map(|s| s as &dyn rusqlite::types::ToSql).collect();
        let rows = stmt.query_map(params_ref.as_slice(), |row| {
            Ok(RunRecord {
                run_id: row.get(0)?,
                subject: row.get(1)?,
                workflow: row.get(2)?,
                workspace: row.get(3)?,
                characterization: serde_json::from_str(&row.get::<_, String>(4)?).unwrap_or(Json::Null),
                objects: serde_json::from_str(&row.get::<_, String>(5)?).unwrap_or(Json::Null),
                metadata: serde_json::from_str(&row.get::<_, String>(6)?).unwrap_or(Json::Null),
            })
        })?;
        let mut out = Vec::new();
        for r in rows {
            let rec = r?;
            if let (Some(feat), Some(minv)) = (feature, min_value) {
                let val = rec
                    .characterization
                    .get(feat)
                    .and_then(|v| v.as_f64())
                    .unwrap_or(f64::NEG_INFINITY);
                if val < minv {
                    continue;
                }
            }
            out.push(rec);
        }
        Ok(out)
    }
}
