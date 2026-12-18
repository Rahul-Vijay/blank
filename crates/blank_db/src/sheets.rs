use crate::Database;
use crate::lists::read_only;
use anyhow::Context;
use blank_core::Sheet;
use sqlx::PgConnection;

/// The kinds of sheet the workspace has.
pub(crate) async fn sheet_kinds(conn: &mut PgConnection) -> anyhow::Result<Vec<String>> {
    let kinds: Vec<String> = sqlx::query_scalar("SELECT kind FROM blank.sheets() AS kind")
        .fetch_all(&mut *conn)
        .await?;
    Ok(kinds)
}

impl Database {
    /// Everything the workspace says about one thing. `None` when there is no such thing,
    /// or the workspace has no sheet of that kind.
    pub fn sheet(
        &self,
        kind: impl Into<String>,
        key: impl Into<String>,
    ) -> impl Future<Output = anyhow::Result<Option<Sheet>>> + Send + 'static {
        let kind = kind.into();
        let key = key.into();
        let db = self.clone();
        self.run(async move {
            read_only(&db, async |conn| {
                let kinds = sheet_kinds(&mut *conn).await?;
                if !kinds.contains(&kind) {
                    return Ok(None);
                }
                let built: Option<String> = sqlx::query_scalar("SELECT blank.sheet($1, $2)::text")
                    .bind(&kind)
                    .bind(&key)
                    .fetch_one(&mut *conn)
                    .await?;
                let mut sheet = built.as_deref().and_then(Sheet::from_json);
                if let Some(sheet) = &mut sheet {
                    sheet.keep_links_to(&kinds);
                }
                Ok(sheet)
            })
            .await
            .context("read the sheet")
        })
    }
}
