//! The calls the server answers.

use blank_protocol::{Failure, Method, Nothing, call, code};
use serde_json::Value;

use crate::shared::Shared;

/// Answers one call.
pub(crate) async fn answer(shared: &Shared, method: &str, params: Value) -> Result<Value, Failure> {
    match method {
        name if name == call::Status::NAME => {
            reply::<call::Status, _, _>(params, |_: Nothing| async move { Ok(shared.status()) })
                .await
        }
        _ => Err(Failure::new(
            code::UNKNOWN_METHOD,
            format!("There is no call named {method}."),
        )),
    }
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
