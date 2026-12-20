//! Running the actions a sheet or a page offers, and checking a page's board moves.

use anyhow::Context;
use blank_core::{AskField, Block, Json, Origin, Page, Sheet};
use sqlx::PgConnection;

use crate::Database;

impl Database {
    /// Runs the workspace's function for an action by its name, in a read-only transaction
    /// as role org, with the statement timeout reads have. Gives back the JSON text it
    /// returned, or `None` when it returned SQL NULL.
    pub fn run_action(
        &self,
        name: String,
        key: Option<String>,
        input: Json,
    ) -> impl Future<Output = anyhow::Result<Option<String>>> + Send + 'static {
        let db = self.clone();
        self.run(async move {
            crate::lists::read_only(&db, async |conn| {
                let built: Option<String> =
                    sqlx::query_scalar("SELECT blank.act($1, $2, $3::jsonb)::text")
                        .bind(&name)
                        .bind(key.as_deref())
                        .bind(input.to_string())
                        .fetch_one(&mut *conn)
                        .await
                        .context("run the action's function")?;
                Ok(built)
            })
            .await
            .context("run the action")
        })
    }

    /// Reads the sheet or page where the action is offered again, and gives back what it
    /// asks for first. `None` when the origin is a list or nothing there offers the action.
    pub fn act_offer(
        &self,
        from: Origin,
        act: String,
    ) -> impl Future<Output = anyhow::Result<Option<Vec<AskField>>>> + Send + 'static {
        let db = self.clone();
        self.run(async move {
            crate::lists::read_only(&db, async |conn| offer_in(&mut *conn, &from, &act).await)
                .await
                .context("read what offers the action")
        })
    }
}

/// Reads what the origin offers for an action: the ask entries of the matching action.
async fn offer_in(
    conn: &mut PgConnection,
    from: &Origin,
    act: &str,
) -> anyhow::Result<Option<Vec<AskField>>> {
    match from {
        Origin::List { .. } => Ok(None),
        Origin::Sheet { at } => sheet_offer(conn, &at.kind, &at.key, act).await,
        Origin::Page { page } => page_offer(conn, page, act).await,
    }
}

/// Reads a sheet again and finds the action it offers by that name.
async fn sheet_offer(
    conn: &mut PgConnection,
    kind: &str,
    key: &str,
    act: &str,
) -> anyhow::Result<Option<Vec<AskField>>> {
    let has: bool = match sqlx::query_scalar("SELECT blank.has_sheet($1)")
        .bind(kind)
        .fetch_one(&mut *conn)
        .await
    {
        Ok(has) => has,
        Err(sqlx::Error::Database(_)) => return Ok(None),
        Err(error) => return Err(error).context("check for the sheet"),
    };
    if !has {
        return Ok(None);
    }
    let built: Option<String> = match sqlx::query_scalar("SELECT blank.sheet($1, $2)::text")
        .bind(kind)
        .bind(key)
        .fetch_one(&mut *conn)
        .await
    {
        Ok(built) => built,
        Err(sqlx::Error::Database(_)) => return Ok(None),
        Err(error) => return Err(error).context("read the sheet"),
    };
    let Some(sheet) = built.as_deref().and_then(Sheet::from_json) else {
        return Ok(None);
    };
    Ok(sheet
        .actions
        .into_iter()
        .find(|button| button.act == act)
        .map(|button| button.ask))
}

/// Reads a page again and finds an action block that offers it by that name.
async fn page_offer(
    conn: &mut PgConnection,
    page_id: &str,
    act: &str,
) -> anyhow::Result<Option<Vec<AskField>>> {
    let has: bool = match sqlx::query_scalar("SELECT blank.has_page($1)")
        .bind(page_id)
        .fetch_one(&mut *conn)
        .await
    {
        Ok(has) => has,
        Err(sqlx::Error::Database(_)) => return Ok(None),
        Err(error) => return Err(error).context("check for the page"),
    };
    if !has {
        return Ok(None);
    }
    let built: Option<String> = match sqlx::query_scalar("SELECT blank.page($1)::text")
        .bind(page_id)
        .fetch_one(&mut *conn)
        .await
    {
        Ok(built) => built,
        Err(sqlx::Error::Database(_)) => return Ok(None),
        Err(error) => return Err(error).context("read the page"),
    };
    let Some(page) = built.as_deref().and_then(Page::from_json) else {
        return Ok(None);
    };
    for block in page.rows.into_iter().flatten() {
        if let Block::Action {
            act: offered, ask, ..
        } = block
            && offered == act
        {
            return Ok(Some(ask));
        }
    }
    Ok(None)
}
