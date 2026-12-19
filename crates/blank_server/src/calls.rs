//! The calls the server answers.

use blank_core::SheetRef;
use blank_db::Database;
use blank_protocol::{Failure, Lists, Method, Nothing, RowsOf, SheetFound, TodayRows, call, code};
use serde_json::Value;

use crate::shared::Shared;

/// Answers one call.
pub(crate) async fn answer(shared: &Shared, method: &str, params: Value) -> Result<Value, Failure> {
    match method {
        name if name == call::Status::NAME => {
            reply::<call::Status, _, _>(params, |_: Nothing| async move { Ok(shared.status()) })
                .await
        }
        name if name == call::Today::NAME => {
            reply::<call::Today, _, _>(params, |_: Nothing| async move {
                let db = open(shared)?;
                let items = db.today().await.map_err(failed)?;
                // The day is one line of the title: Today is shown without it.
                let day = match db.day().await {
                    Ok(day) => Some(day),
                    Err(error) => {
                        tracing::warn!(reason = %format!("{error:#}"), "the day could not be read");
                        None
                    }
                };
                Ok(TodayRows { day, items })
            })
            .await
        }
        name if name == call::Lists::NAME => {
            reply::<call::Lists, _, _>(params, |_: Nothing| async move {
                let lists = open(shared)?.lists().await.map_err(failed)?;
                Ok(Lists { lists })
            })
            .await
        }
        name if name == call::Rows::NAME => {
            reply::<call::Rows, _, _>(params, |asked: RowsOf| async move {
                open(shared)?
                    .list_page(asked.list, asked.scope, asked.limit, asked.offset)
                    .await
                    .map_err(failed)
            })
            .await
        }
        name if name == call::Sheet::NAME => {
            reply::<call::Sheet, _, _>(params, |at: SheetRef| async move {
                let sheet = open(shared)?.sheet(at.kind, at.key).await.map_err(failed)?;
                Ok(SheetFound { sheet })
            })
            .await
        }
        _ => Err(Failure::new(
            code::UNKNOWN_METHOD,
            format!("There is no call named {method}."),
        )),
    }
}

/// The database, or the failure that says the workspace is not open.
fn open(shared: &Shared) -> Result<Database, Failure> {
    shared
        .database()
        .ok_or_else(|| Failure::new(code::NOT_OPEN, "The workspace is not open."))
}

/// The failure that says the server could not do what was asked, and why.
fn failed(error: anyhow::Error) -> Failure {
    Failure::new(code::FAILED, format!("{error:#}"))
}

/// Reads what a call was asked with, runs it and writes down what it answers.
async fn reply<M, F, Fut>(params: Value, run: F) -> Result<Value, Failure>
where
    M: Method,
    F: FnOnce(M::Params) -> Fut,
    Fut: Future<Output = Result<M::Answer, Failure>>,
{
    let params = serde_json::from_value(params)
        .map_err(|error| Failure::new(code::INVALID_PARAMS, format!("{}: {error}", M::NAME)))?;
    let answer = run(params).await?;
    serde_json::to_value(answer).map_err(|error| Failure::new(code::FAILED, error.to_string()))
}
