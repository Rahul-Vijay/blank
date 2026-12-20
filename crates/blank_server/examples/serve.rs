//! Starts the Blank server and checks what it answers: on a throwaway workspace, which is
//! empty, or on the sample workspace in the folder given as the argument.

use std::{
    io::{BufRead, BufReader, Write},
    net::TcpStream,
    path::{Path, PathBuf},
    process::{Command, ExitCode},
    time::{Duration, SystemTime, UNIX_EPOCH},
};

use anyhow::Context;
use blank_client::{Connection, LocalServer, Notices, Setup};
use blank_core::{AiChoice, ItemState, SheetRef};
use blank_core::{Origin, RowRef};
use blank_protocol::{ChangeRef, HandChange, OptionsOf, RowOf};
use blank_protocol::{
    Decision, Failure, Method, Nothing, Notice, RowsOf, Status, WS_PATH, WorkspacePhase, call,
    code, ws_path_and_query,
};
use tokio::runtime::Runtime;

use blank_core::SortBy;
use blank_protocol::PageRef;
use blank_protocol::{Act, ValuesOf};

/// How long the workspace may take to open. The first run on a computer downloads Postgres.
const OPEN_WAIT: Duration = Duration::from_secs(180);

/// How many rows of each list the check asks for.
const ROWS: u32 = 50;

#[derive(Default)]
struct Checks {
    failed: bool,
}

impl Checks {
    fn record(&mut self, name: &str, ok: bool) {
        if ok {
            println!("PASS {name}");
        } else {
            println!("FAIL {name}");
            self.failed = true;
        }
    }

    fn result(&mut self, name: &str, result: anyhow::Result<bool>) {
        match result {
            Ok(ok) => self.record(name, ok),
            Err(error) => {
                println!("  error: {error:#}");
                self.record(name, false);
            }
        }
    }
}

/// A call no server knows.
struct Later;

impl Method for Later {
    const NAME: &'static str = "later";
    type Params = Nothing;
    type Answer = Nothing;
}

fn main() -> ExitCode {
    // The check starts this same program again as the server.
    if let Some(ended) = blank_server::run_if_asked() {
        return ended;
    }

    // A folder that was given holds a sample workspace, and is kept.
    let sample = std::env::args().nth(1).map(PathBuf::from);
    let state_dir = sample.clone().unwrap_or_else(throwaway_state_dir);
    let mut checks = Checks::default();
    if let Err(error) = run(&state_dir, sample.is_some(), &mut checks) {
        println!("FAIL serve: {error:#}");
        checks.failed = true;
    }
    if sample.is_none() && state_dir.exists() {
        match std::fs::remove_dir_all(&state_dir) {
            Ok(()) => checks.record("remove throwaway state directory", true),
            Err(error) => {
                println!("  error: {error:#}");
                checks.record("remove throwaway state directory", false);
            }
        }
    }
    if checks.failed {
        ExitCode::FAILURE
    } else {
        ExitCode::SUCCESS
    }
}

fn run(state_dir: &Path, sample: bool, checks: &mut Checks) -> anyhow::Result<()> {
    let program = std::env::current_exe().context("find this program")?;
    let mut server = LocalServer::start(&program, setup(state_dir))?;
    checks.record(
        "the server starts and says where it listens",
        server.port() != 0,
    );

    let port = server.port();
    let bearer = format!("Bearer {}", server.secret());
    let door = ws_path_and_query();
    checks.result(
        "a request without the secret is turned away",
        knock(port, &door, &[]).map(|status| status == 401),
    );
    checks.result(
        "a wrong secret is turned away",
        knock(port, &door, &[("Authorization", "Bearer wrong")]).map(|status| status == 401),
    );
    checks.result(
        "a web page is turned away",
        knock(
            port,
            &door,
            &[
                ("Authorization", bearer.as_str()),
                ("Origin", "https://example.com"),
            ],
        )
        .map(|status| status == 403),
    );
    checks.result(
        "another version of the protocol is turned away",
        knock(
            port,
            &format!("{WS_PATH}?protocol=0"),
            &[("Authorization", bearer.as_str())],
        )
        .map(|status| status == 426),
    );
    checks.result(
        "the app is let in",
        knock(port, &door, &[("Authorization", bearer.as_str())]).map(|status| status == 101),
    );

    let (link, mut notices) = server.connect()?;
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_time()
        .build()
        .context("start a runtime to wait on")?;
    let asked = runtime.block_on(ask(&link, &mut notices, sample, checks));

    // This server has the workspace open, so a second one on the same folder cannot.
    let second = second_server(&program, state_dir, &runtime, checks);
    let still = runtime.block_on(link.call::<call::Today>(Nothing {}));
    checks.record(
        "the first server still has the workspace open",
        still.is_ok(),
    );
    drop(link);

    // End this check's own server child on purpose, by the process id it holds, and see the
    // client notice that it ended and start it again.
    let ended = server.ended();
    let pid = server.pid();
    let killed = Command::new("kill")
        .arg("-TERM")
        .arg(pid.to_string())
        .status()
        .is_ok_and(|status| status.success());
    checks.record("the check ends its own server child", killed);
    let noticed = runtime.block_on(async {
        tokio::time::timeout(Duration::from_secs(10), ended.wait())
            .await
            .is_ok()
    });
    checks.record("the client notices that its server child ended", noticed);
    let restarted = server.restart();
    checks.record(
        "the client starts the server again and connects to it",
        restarted.is_ok(),
    );
    let (link, mut notices) = restarted?;
    let working = runtime.block_on(async {
        let opened = tokio::time::timeout(OPEN_WAIT, opened(&link, &mut notices)).await;
        match opened {
            Ok(Ok(status)) => {
                status.workspace == WorkspacePhase::Open
                    && link.call::<call::Today>(Nothing {}).await.is_ok()
            }
            _ => false,
        }
    });
    checks.record(
        "the server that started again has the workspace open and answers",
        working,
    );
    let (model, effort) = listed_choice()?;
    let kept = runtime.block_on(link.call::<call::Settings>(Nothing {}));
    checks.record(
        "the AI choice survives a server restart",
        kept.is_ok_and(|settings| {
            settings.ai.model.as_deref() == Some(model.as_str())
                && settings.ai.effort.as_deref() == Some(effort.as_str())
        }),
    );
    let cleared = runtime.block_on(link.call::<call::SetAi>(AiChoice {
        model: None,
        effort: None,
    }));
    checks.record(
        "the choice is put back to none before the check ends",
        cleared.is_ok_and(|settings| settings.ai.model.is_none() && settings.ai.effort.is_none()),
    );
    drop(link);

    checks.record("the server stops when the app leaves", server.stop());
    checks.record(
        "the database stopped with it",
        !state_dir.join("data").join("postmaster.pid").exists(),
    );
    asked.and(second)
}

/// Everything that is asked over the connection.
async fn ask(
    link: &Connection,
    notices: &mut Notices,
    sample: bool,
    checks: &mut Checks,
) -> anyhow::Result<()> {
    let status = tokio::time::timeout(OPEN_WAIT, opened(link, notices))
        .await
        .context("the workspace did not open in time")??;
    checks.record(
        "the workspace opens",
        status.workspace == WorkspacePhase::Open,
    );

    let unknown = link.call::<Later>(Nothing {}).await;
    checks.record(
        "a call the server does not know is refused",
        refused_with(unknown, code::UNKNOWN_METHOD),
    );

    let offered = blank_agent::choices(blank_agent::SCRIPTED);
    let settings = link.call::<call::Settings>(Nothing {}).await?;
    checks.record(
        "settings answers the stand-in's lists, no choice and the version",
        settings.ai.models == offered.models
            && settings.ai.efforts == offered.efforts
            && settings.ai.model.is_none()
            && settings.ai.effort.is_none()
            && settings.version == env!("CARGO_PKG_VERSION"),
    );
    let (model, effort) = listed_choice()?;
    let chosen = link
        .call::<call::SetAi>(AiChoice {
            model: Some(model.clone()),
            effort: Some(effort.clone()),
        })
        .await?;
    checks.record(
        "set_ai with a listed model and effort answers them as chosen",
        chosen.ai.model.as_deref() == Some(model.as_str())
            && chosen.ai.effort.as_deref() == Some(effort.as_str())
            && chosen.ai.models == offered.models
            && chosen.ai.efforts == offered.efforts
            && chosen.version == settings.version,
    );
    let after = link.call::<call::Settings>(Nothing {}).await?;
    checks.record("settings after that answers the same", after == chosen);

    let refused_model = link
        .call::<call::SetAi>(AiChoice {
            model: Some("not-offered".to_string()),
            effort: None,
        })
        .await;
    let refused_effort = link
        .call::<call::SetAi>(AiChoice {
            model: None,
            effort: Some("not-offered".to_string()),
        })
        .await;
    let unchanged = link.call::<call::Settings>(Nothing {}).await?;
    checks.record(
        "set_ai with a name that is not listed is refused and changes nothing",
        refused_with(refused_model, code::INVALID_PARAMS)
            && refused_with(refused_effort, code::INVALID_PARAMS)
            && unchanged == chosen,
    );

    let cleared = link
        .call::<call::SetAi>(AiChoice {
            model: None,
            effort: None,
        })
        .await?;
    let after_cleared = link.call::<call::Settings>(Nothing {}).await?;
    checks.record(
        "set_ai with both None clears the choice",
        cleared.ai.model.is_none() && cleared.ai.effort.is_none() && after_cleared == cleared,
    );
    // Leave a choice for the restarted server below to find.
    link.call::<call::SetAi>(AiChoice {
        model: Some(model),
        effort: Some(effort),
    })
    .await?;

    let lists = link.call::<call::Lists>(Nothing {}).await?.lists;
    let names: Vec<String> = lists
        .iter()
        .map(|list| match list.count {
            Some(count) => format!("{} {count}", list.name),
            None => list.name.clone(),
        })
        .collect();
    if names.is_empty() {
        println!("lists: none");
    } else {
        println!("lists: {}", names.join(", "));
    }
    // A sample workspace has lists, and an empty one has none.
    checks.record("the lists are read", lists.is_empty() != sample);

    let most = u64::from(ROWS);
    let mut read = 0;
    for list in &lists {
        let page = link.call::<call::Rows>(rows_of(&list.id, None)).await?;
        let whole = page.rows.iter().all(|row| row.len() == page.columns.len());
        let counted = list
            .count
            .is_none_or(|count| page.rows.len() as u64 == count.min(most));
        if !page.columns.is_empty() && whole && counted {
            read += 1;
        }
    }
    checks.record("every list's rows are read", read == lists.len());

    // A list that is split into processes: the rows of its first one.
    let split = lists
        .iter()
        .find_map(|list| Some((list, list.scopes.first()?)));
    if let Some((list, scope)) = split {
        let page = link
            .call::<call::Rows>(rows_of(&list.id, Some(&scope.name)))
            .await?;
        println!(
            "process: {} of {}, {} rows",
            scope.name, list.name, scope.count
        );
        checks.record(
            "a process's rows are read",
            page.rows.len() as u64 == scope.count.min(most),
        );
    }

    let today = link.call::<call::Today>(Nothing {}).await?;
    println!(
        "today: {} rows, {}",
        today.items.len(),
        today.day.as_deref().unwrap_or("no day")
    );
    checks.record(
        "Today is read",
        today.day.is_some() && today.items.is_empty() != sample,
    );

    let nothing = link
        .call::<call::Sheet>(SheetRef {
            kind: "nothing".to_string(),
            key: "0".to_string(),
        })
        .await?;
    checks.record(
        "a sheet that is not there reads as none",
        nothing.sheet.is_none(),
    );

    let pages = link.call::<call::Pages>(Nothing {}).await?;
    if sample {
        let mut readable = true;
        for summary in &pages.pages {
            let found = link
                .call::<call::Page>(PageRef {
                    page: summary.id.clone(),
                })
                .await?;
            if found.page.is_none() {
                readable = false;
            }
        }
        checks.record("every page on the sample workspace is read", readable);
    } else {
        checks.record("an empty workspace has no pages", pages.pages.is_empty());
    }
    let page = link
        .call::<call::Page>(PageRef {
            page: "nothing".to_string(),
        })
        .await?;
    checks.record(
        "a page that is not there reads as none",
        page.page.is_none(),
    );

    if let Some(about) = today.items.iter().find_map(|item| item.about.clone()) {
        let found = link.call::<call::Sheet>(about).await?;
        if let Some(sheet) = &found.sheet {
            println!("sheet: {} ({})", sheet.title, sheet.sub);
        }
        checks.record(
            "a sheet is read",
            found.sheet.is_some_and(|sheet| !sheet.title.is_empty()),
        );
    }

    // On a sample workspace the first waiting row is approved, and the approval taken back.
    if let Some(row) = today
        .items
        .iter()
        .find(|item| item.state == ItemState::Waiting)
    {
        // Whatever the server said so far is not about this decision.
        while notices.try_recv().is_ok() {}
        let approved = link
            .call::<call::Approve>(Decision { proposal: row.id })
            .await?;
        let told = tokio::time::timeout(Duration::from_secs(5), changed(notices)).await;
        let after = link.call::<call::Today>(Nothing {}).await?;
        println!("decided about: {}", row.name);
        checks.record(
            "a row is approved",
            approved.done
                && after
                    .items
                    .iter()
                    .any(|item| item.id == row.id && item.state == ItemState::Approved),
        );
        checks.record(
            "the app is told that the workspace changed",
            matches!(told, Ok(true)),
        );

        let undone = link
            .call::<call::Undo>(Decision { proposal: row.id })
            .await?;
        let after = link.call::<call::Today>(Nothing {}).await?;
        checks.record(
            "the approval is taken back",
            undone.done
                && after
                    .items
                    .iter()
                    .any(|item| item.id == row.id && item.asks()),
        );

        let again = link.call::<call::Undo>(Decision { proposal: row.id }).await;
        checks.record(
            "a decision that cannot be carried out is refused",
            refused_with(again, code::FAILED),
        );
    }

    // The calls for changes a person makes by hand answer over the wire even when the
    // workspace has no such list or table.
    let missing_list = Origin::List {
        list: "no_such_list".to_string(),
    };
    let refused_change = link
        .call::<call::Change>(HandChange {
            from: missing_list.clone(),
            changes: Vec::new(),
        })
        .await?;
    checks.record(
        "a hand change from a list that does not exist is refused with its sentence",
        !refused_change.done
            && refused_change.refusal.as_deref() == Some("That cannot be changed by hand."),
    );

    let row = link
        .call::<call::Row>(RowOf {
            row: RowRef {
                table: "no_such_table".to_string(),
                key: serde_json::json!({"id": 1}),
            },
            from: missing_list.clone(),
        })
        .await?;
    checks.record(
        "a row from a list that does not exist answers no values",
        row.values.is_none(),
    );

    let offered = link
        .call::<call::Options>(OptionsOf {
            from: missing_list.clone(),
            table: "no_such_table".to_string(),
            column: "no_such_column".to_string(),
            search: None,
            limit: 10,
        })
        .await?;
    checks.record(
        "options for a list that does not exist answer none",
        offered.options.is_empty() && !offered.more,
    );

    let missing_change = link
        .call::<call::UndoChange>(ChangeRef {
            change: 1_000_000_000,
        })
        .await?;
    checks.record(
        "taking back an id that does not exist is refused with its sentence",
        !missing_change.done
            && missing_change.refusal.as_deref() == Some("There is nothing to take back."),
    );

    // The calls for actions, sorting and a column's values answer over the wire too.
    let missing_act = link
        .call::<call::Act>(Act {
            from: Origin::Sheet {
                at: SheetRef {
                    kind: "nothing".to_string(),
                    key: "0".to_string(),
                },
            },
            act: "nothing".to_string(),
            input: serde_json::json!({}),
        })
        .await?;
    checks.record(
        "an action from a sheet that does not exist is refused with its sentence",
        !missing_act.done
            && missing_act.refusal.as_deref() == Some("That cannot be done from here."),
    );

    let sort_list = lists
        .first()
        .map(|list| list.id.clone())
        .unwrap_or_else(|| "no_such_list".to_string());
    let bad_sort = link
        .call::<call::Rows>(RowsOf {
            list: sort_list,
            scope: None,
            limit: ROWS,
            offset: 0,
            sort: Some(SortBy {
                column: "No such column".to_string(),
                descending: false,
            }),
            search: None,
            filters: Vec::new(),
        })
        .await;
    checks.record(
        "a sort on a column the list does not have fails with INVALID_PARAMS",
        refused_with(bad_sort, code::INVALID_PARAMS),
    );

    if let Some(list) = lists.first() {
        let page = link.call::<call::Rows>(rows_of(&list.id, None)).await?;
        if let Some(column) = page.columns.first() {
            let values = link
                .call::<call::Values>(ValuesOf {
                    list: list.id.clone(),
                    column: column.name.clone(),
                    scope: None,
                    limit: 10,
                })
                .await;
            checks.record(
                "values answers for a column of a list the folder has",
                values.is_ok_and(|found| found.values.iter().all(|value| value.count > 0)),
            );
        }
    } else {
        let values = link
            .call::<call::Values>(ValuesOf {
                list: "no_such_list".to_string(),
                column: "No such column".to_string(),
                scope: None,
                limit: 10,
            })
            .await;
        checks.record(
            "values is answered over the wire and refuses a column the list has not",
            refused_with(values, code::INVALID_PARAMS),
        );
    }
    Ok(())
}

/// Asks where the server stands, and waits while it says the workspace is still opening.
async fn opened(link: &Connection, notices: &mut Notices) -> anyhow::Result<Status> {
    let mut status = link.call::<call::Status>(Nothing {}).await?;
    while status.workspace == WorkspacePhase::Opening {
        match notices.recv().await {
            Some(Notice::Status(next)) => status = next,
            Some(Notice::Changed) => {}
            None => anyhow::bail!("the connection closed while the workspace was opening"),
        }
    }
    Ok(status)
}

/// Asks for the first rows of a list, or of one of its processes.
fn rows_of(list: &str, scope: Option<&str>) -> RowsOf {
    RowsOf {
        list: list.to_string(),
        scope: scope.map(str::to_string),
        limit: ROWS,
        offset: 0,
        sort: None,
        search: None,
        filters: Vec::new(),
    }
}

/// Whether a call was refused with that code.
fn refused_with<T>(answer: anyhow::Result<T>, code: i64) -> bool {
    answer.is_err_and(|error| {
        error
            .downcast_ref::<Failure>()
            .is_some_and(|failure| failure.code == code)
    })
}

/// Waits for the server to say that the workspace changed. False when the connection closes
/// first.
async fn changed(notices: &mut Notices) -> bool {
    loop {
        match notices.recv().await {
            Some(Notice::Changed) => return true,
            Some(_) => {}
            None => return false,
        }
    }
}

/// Starts a second server on a workspace that another server has open, and checks that it
/// says so and answers nothing about the workspace.
fn second_server(
    program: &Path,
    state_dir: &Path,
    runtime: &Runtime,
    checks: &mut Checks,
) -> anyhow::Result<()> {
    let mut server = LocalServer::start(program, setup(state_dir))?;
    let (link, mut notices) = server.connect()?;
    let status = runtime
        .block_on(async { tokio::time::timeout(OPEN_WAIT, opened(&link, &mut notices)).await })
        .context("the second server did not say where it stands")??;
    checks.record(
        "a second server says the workspace is already open",
        matches!(&status.workspace, WorkspacePhase::Failed { reason } if reason.contains("already open")),
    );
    let today = runtime.block_on(link.call::<call::Today>(Nothing {}));
    checks.record(
        "a call is refused while the workspace is not open",
        refused_with(today, code::NOT_OPEN),
    );
    drop(link);
    checks.record("the second server stops", server.stop());
    Ok(())
}

/// Asks for a WebSocket connection by hand, and gives the status the server answers with.
fn knock(port: u16, path: &str, headers: &[(&str, &str)]) -> anyhow::Result<u16> {
    let mut stream = TcpStream::connect(("127.0.0.1", port)).context("reach the server")?;
    stream.set_read_timeout(Some(Duration::from_secs(5)))?;
    let mut request = format!(
        "GET {path} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nConnection: Upgrade\r\nUpgrade: websocket\r\nSec-WebSocket-Version: 13\r\nSec-WebSocket-Key: dGhlIHNhbXBsZSBub25jZQ==\r\n"
    );
    for (name, value) in headers {
        request.push_str(&format!("{name}: {value}\r\n"));
    }
    request.push_str("\r\n");
    stream.write_all(request.as_bytes())?;
    let mut line = String::new();
    BufReader::new(stream)
        .read_line(&mut line)
        .context("read the server's answer")?;
    line.split_whitespace()
        .nth(1)
        .and_then(|status| status.parse().ok())
        .with_context(|| format!("understand the server's answer: {line}"))
}

/// The first model and effort the stand-in offers.
fn listed_choice() -> anyhow::Result<(String, String)> {
    let offered = blank_agent::choices(blank_agent::SCRIPTED);
    let model = offered
        .models
        .first()
        .context("the stand-in offers a model")?
        .id
        .clone();
    let effort = offered
        .efforts
        .first()
        .context("the stand-in offers an effort")?
        .id
        .clone();
    Ok((model, effort))
}

/// What a server is started with for the workspace in `state_dir`.
fn setup(state_dir: &Path) -> Setup {
    Setup {
        state_dir: Some(state_dir.to_path_buf()),
        agent: Some(blank_agent::SCRIPTED.to_string()),
        ..Setup::default()
    }
}

fn throwaway_state_dir() -> PathBuf {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_nanos())
        .unwrap_or(0);
    std::env::temp_dir().join(format!(
        "blank_server_serve_{}_{}",
        std::process::id(),
        nanos
    ))
}
