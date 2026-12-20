//! Runs Blank's adapter for Claude Code on a stand-in program and checks how requests go.
//! The stand-in is this same program started again with Claude Code's arguments. It speaks
//! the lines recorded from Claude Code, and writes a report when a request asks for one.

use std::{
    collections::BTreeMap,
    env::args_os,
    ffi::OsString,
    fmt::{self, Display},
    future::Future,
    io::{BufRead, BufReader, Read, Write},
    path::{Path, PathBuf},
    process::ExitCode,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

use blank_agent::{Ending, Event, How, Session, Start, Tools, TurnInput};
use blank_core::{AiStanding, AiState, TurnFailure};
use serde_json::{Value, json};

/// The variables an enclosing Claude Code session sets, which the program must not inherit.
const REMOVED: &[&str] = &[
    "CLAUDECODE",
    "CLAUDE_AGENT_SDK_VERSION",
    "CLAUDE_CODE_CHILD_NOTES_DIR",
    "CLAUDE_CODE_CHILD_SESSION",
    "CLAUDE_CODE_ENTRYPOINT",
    "CLAUDE_CODE_EXECPATH",
    "CLAUDE_CODE_EXPERIMENTAL_AGENT_TEAMS",
    "CLAUDE_CODE_MESSAGING_SOCKET",
    "CLAUDE_CODE_MESSAGING_TOKEN",
    "CLAUDE_CODE_SESSION_ATTENDED",
    "CLAUDE_CODE_SESSION_ID",
    "CLAUDE_CODE_STARTER_READS_FOLDER_SETTINGS",
    "CLAUDE_CODE_TASK_LIST_ID",
    "CLAUDE_EFFORT",
    "CLAUDE_PID",
];

/// The tools' address the check hands the adapter.
const TOOLS_URL: &str = "http://127.0.0.1:50123/mcp";

/// The tools' secret the check hands the adapter.
const TOOLS_SECRET: &str = "blank-tools-secret-for-the-check";

/// How long a check waits for a request to end.
const REQUEST_WAIT: Duration = Duration::from_secs(25);

/// The file the stand-in writes in its folder when a slow start begins.
const SLOW_START_BEGAN: &str = "stand-in-slow-start-began";

/// The file the stand-in writes in its folder when a slow-starting program is handed a request.
const SLOW_START_REQUEST: &str = "stand-in-slow-start-request";

/// How long the stand-in takes to answer its start when asked to be slow.
const SLOW_START: Duration = Duration::from_secs(5);

/// The file the stand-in hangs on `auth status` writes its process id to, next to itself.
const HANG_AUTH_PID: &str = "stand-in-hang-auth-pid";

/// The subfolder of the throwaway folder where the look that starts a child is checked.
const GIVE_UP_CHILD_FOLDER: &str = "give-up-child";

/// The file the stand-in that starts a child writes the child's process id to, next to itself.
const HANG_CHILD_PID: &str = "stand-in-hang-child-pid";

/// The file the installer stand-in that hangs writes its own process id to, next to itself.
const INSTALL_HANG_PID: &str = "stand-in-install-hang-pid";

/// The file the installer stand-in that hangs writes its child's process id to, next to
/// itself.
const INSTALL_HANG_CHILD_PID: &str = "stand-in-install-hang-child-pid";

/// The file the sign-in stand-in that hangs writes its own process id to, next to itself.
const SIGN_IN_HANG_PID: &str = "stand-in-sign-in-hang-pid";

/// The file the sign-in stand-in that hangs writes its child's process id to, next to itself.
const SIGN_IN_HANG_CHILD_PID: &str = "stand-in-sign-in-hang-child-pid";

/// How long the child that keeps the stand-in's output open stays alive.
const HOLD_OPEN: Duration = Duration::from_millis(1500);

/// The made-up values the stand-in prints about the account besides `loggedIn`, which must
/// never come back out of the adapter.
const MADE_UP_VALUES: &[&str] = &[
    "person@example.com",
    "Example Org",
    "org-example",
    "max",
    "/Users/person/example-project",
    "oauth_token",
];

/// The error a failed check reports, without the person's or the program's words.
#[derive(Debug)]
struct Problem(String);

impl Display for Problem {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "{}", self.0)
    }
}

impl std::error::Error for Problem {}

impl From<std::io::Error> for Problem {
    fn from(error: std::io::Error) -> Problem {
        Problem(format!("input or output failed: {error}"))
    }
}

impl From<serde_json::Error> for Problem {
    fn from(error: serde_json::Error) -> Problem {
        Problem(format!("JSON could not be read: {error}"))
    }
}

/// A checked value.
type Checked<T> = Result<T, Problem>;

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
}

fn main() -> ExitCode {
    // The adapter starts this same program with Claude Code's arguments as the stand-in.
    if args_os().nth(1).is_some_and(|argument| argument == "-p") {
        return stand_in_main();
    }
    // A program that hangs is this same program started to sleep until it is ended.
    if args_os()
        .nth(1)
        .is_some_and(|argument| argument == "--hang")
    {
        return hang_main();
    }
    // A check of the inherited environment starts this program again with marked variables.
    if args_os()
        .nth(1)
        .is_some_and(|argument| argument == "--env-check")
    {
        return env_child_main();
    }
    // A stand-in that hangs starts this program again to keep its output open for a while.
    if args_os()
        .nth(1)
        .is_some_and(|argument| argument == "--hold-open")
    {
        return hold_open_main();
    }
    // A check of the arguments a start gets runs in a child of its own, so its environment
    // can name a model without touching this process's.
    if args_os()
        .nth(1)
        .is_some_and(|argument| argument == "--args-check")
    {
        return args_check_main();
    }
    // A stand-in installer is this same program under a name of its own, with no arguments.
    if started_name().is_some_and(|name| name.starts_with("claude-install-")) {
        return install_stand_in_main();
    }
    // A stand-in sign-in is this same program under a name of its own with `auth login`.
    if args_os().nth(1).is_some_and(|argument| argument == "auth")
        && args_os().nth(2).is_some_and(|argument| argument == "login")
    {
        return sign_in_stand_in_main();
    }
    // The adapter asks this same program how Claude Code stands with Claude Code's commands.
    if args_os()
        .nth(1)
        .is_some_and(|argument| argument == "--version" || argument == "auth")
    {
        return probe_main();
    }

    let stand_in = match std::env::current_exe() {
        Ok(program) => program,
        Err(error) => {
            println!("FAIL find this program: {error}");
            return ExitCode::FAILURE;
        }
    };
    let folder = throwaway("claude_check");
    if let Err(error) = std::fs::create_dir_all(&folder) {
        println!("FAIL make the throwaway folder: {error}");
        return ExitCode::FAILURE;
    }
    let folder = std::fs::canonicalize(&folder).unwrap_or(folder);
    let runtime = match tokio::runtime::Builder::new_current_thread()
        .enable_time()
        .build()
    {
        Ok(runtime) => runtime,
        Err(error) => {
            println!("FAIL start a runtime to wait on: {error}");
            return ExitCode::FAILURE;
        }
    };

    let mut checks = Checks::default();
    let mut child_checked = false;
    if let Err(error) =
        runtime.block_on(run_all(&stand_in, &folder, &mut checks, &mut child_checked))
    {
        println!("FAIL checks: {error}");
        checks.failed = true;
    }
    drop(runtime);
    let held = std::fs::read_to_string(folder.join(GIVE_UP_CHILD_FOLDER).join(HANG_CHILD_PID))
        .ok()
        .and_then(|text| text.trim().parse::<u32>().ok());
    if let Err(error) = std::fs::remove_dir_all(&folder) {
        println!("FAIL remove the throwaway folder: {error}");
        checks.failed = true;
    }
    if let Some(pid) = held {
        let deadline = Instant::now() + Duration::from_secs(2);
        let mut alive = process_alive(pid).unwrap_or(false);
        while alive && Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(20));
            alive = process_alive(pid).unwrap_or(false);
        }
        if alive {
            println!("FAIL wait for the child the stand-in left behind");
            checks.failed = true;
        }
    } else if child_checked {
        println!("FAIL find the child the stand-in left behind");
        checks.failed = true;
    }
    if checks.failed {
        ExitCode::FAILURE
    } else {
        ExitCode::SUCCESS
    }
}

/// Records one check's result, turning an error into a failed line.
async fn attempt<F>(checks: &mut Checks, name: &str, checking: F)
where
    F: Future<Output = Checked<bool>>,
{
    match checking.await {
        Ok(ok) => checks.record(name, ok),
        Err(error) => {
            println!("  error: {error}");
            checks.record(name, false);
        }
    }
}

/// Runs every check in the order the brief lists them.
async fn run_all(
    stand_in: &Path,
    folder: &Path,
    checks: &mut Checks,
    child_checked: &mut bool,
) -> Checked<()> {
    // A look at a program that hangs on its sign-in check starts now, so that its wait
    // passes while the other checks run.
    let hang_path = linked(stand_in, folder, "claude-stand-in-hang")?;
    let mut hang_look = Some(std::thread::spawn(move || {
        blank_agent::standing(blank_agent::CLAUDE, Some(&hang_path))
    }));
    attempt(
        checks,
        "1: a request completes with the program's last words, and the conversation's name is told once",
        check_1(stand_in, folder),
    )
    .await;
    attempt(
        checks,
        "2: the program is started with exactly the arguments above, in its folder, and the tools' secret is in none of its arguments or environment variables",
        check_2(stand_in, folder),
    )
    .await;
    attempt(
        checks,
        "3: the listed variables are taken out of the program's environment and others are left",
        check_3(stand_in, folder),
    )
    .await;
    attempt(
        checks,
        "4: the tools' address and secret reach the program through the mcp_set_servers line",
        check_4(stand_in, folder),
    )
    .await;
    attempt(
        checks,
        "5: a second request goes to the same program and the same conversation, and the name is not told again",
        check_5(stand_in, folder),
    )
    .await;
    attempt(
        checks,
        "6: the request's text is said alone without a view, and the view, an empty line, The person typed: and said with one",
        check_6(stand_in, folder),
    )
    .await;
    attempt(
        checks,
        "7: Activity(think) is told at the start and again after a tool's result",
        check_7(stand_in, folder),
    )
    .await;
    attempt(
        checks,
        "8: a request that is interrupted ends as stopped, and the session takes another request",
        check_8(stand_in, folder),
    )
    .await;
    attempt(
        checks,
        "9: a result for another request, or without a uuid, is passed over",
        check_9(stand_in, folder),
    )
    .await;
    attempt(
        checks,
        "10: a program that ends in the middle of a request: failed, not reusable, the session closes",
        check_10(stand_in, folder),
    )
    .await;
    attempt(
        checks,
        "11: a program that ends between two requests: the session closes",
        check_11(stand_in, folder),
    )
    .await;
    attempt(
        checks,
        "12: a conversation is picked up again (--resume is passed, the name is not told)",
        check_12(stand_in, folder),
    )
    .await;
    attempt(
        checks,
        "13: a conversation that is gone is started anew, and the new name is told",
        check_13(stand_in, folder),
    )
    .await;
    attempt(
        checks,
        "14: a conversation that gives no answer is started anew after the wait, and the new name is told (this line takes 15 s)",
        check_14(stand_in, folder),
    )
    .await;
    attempt(
        checks,
        "15: a program that is not there: not_installed",
        check_15(stand_in, folder),
    )
    .await;
    attempt(
        checks,
        "16: nobody signed in, found at the start: not_signed_in",
        check_16(stand_in, folder),
    )
    .await;
    attempt(
        checks,
        "17: nobody signed in, found during a request: not_signed_in, with the program's words",
        check_17(stand_in, folder),
    )
    .await;
    attempt(
        checks,
        "18: out of allowance: limit, with the program's words, and the session takes another request",
        check_18(stand_in, folder),
    )
    .await;
    attempt(
        checks,
        "19: any other failure: agent, with the program's words",
        check_19(stand_in, folder),
    )
    .await;
    attempt(
        checks,
        "20: tools that cannot be reached: failed, with the sentence from the table",
        check_20(stand_in, folder),
    )
    .await;
    let mut stopped = None;
    attempt(
        checks,
        "21: a request interrupted while the program starts ends as stopped within a second, and the program is never handed it",
        check_21(stand_in, folder, &mut stopped),
    )
    .await;
    attempt(
        checks,
        "22: after that stop, the session is closed and no program is left",
        check_22(&mut stopped),
    )
    .await;
    tokio::time::sleep(Duration::from_millis(150)).await;
    attempt(
        checks,
        "23: at the end, every program the check started is gone",
        check_23(stand_in),
    )
    .await;
    attempt(
        checks,
        "24: the stand-in is ready with no version, and an adapter this copy cannot run has nothing to say",
        check_24(),
    )
    .await;
    attempt(
        checks,
        "25: Claude Code stands ready with its version",
        check_25(stand_in),
    )
    .await;
    attempt(
        checks,
        "26: nobody signed in: not_signed_in, with its version, though the program exits with 1",
        check_26(stand_in, folder),
    )
    .await;
    attempt(
        checks,
        "27: a program that is not there: not_installed",
        check_27(folder),
    )
    .await;
    attempt(
        checks,
        "28: an answer about the sign-in that cannot be read: unknown",
        check_28(stand_in, folder),
    )
    .await;
    attempt(
        checks,
        "29: a program whose version cannot be read is still installed, with no version",
        check_29(stand_in, folder),
    )
    .await;
    attempt(
        checks,
        "30: a program that does not end in time: unknown, and nothing is left running",
        check_30(folder, &mut hang_look),
    )
    .await;
    attempt(
        checks,
        "31: none of the other values Claude Code prints about the account comes out of the adapter",
        check_31(stand_in),
    )
    .await;
    attempt(
        checks,
        "32: Claude Code's standing says the line to sign in and its setup page in more than one state, and the stand-in says neither",
        check_32(stand_in, folder),
    )
    .await;
    attempt(
        checks,
        "33: a look at the program that hangs, told to give up a moment after it began, ends well within a second and leaves nothing running",
        check_33(stand_in, folder),
    )
    .await;
    attempt(
        checks,
        "34: a look at a program that starts a child keeping its output open, told to give up a moment after it began, ends well within a second and leaves the program gone",
        check_34(stand_in, folder, child_checked),
    )
    .await;
    attempt(
        checks,
        "35: an installer that ends cleanly: done, it ran, and it got no input",
        check_35(stand_in, folder),
    )
    .await;
    attempt(
        checks,
        "36: an installer that ends with an error: failed",
        check_36(stand_in, folder),
    )
    .await;
    attempt(
        checks,
        "37: an installer path that is no program: not started",
        check_37(folder),
    )
    .await;
    attempt(
        checks,
        "38: an installer that prints far more than a pipe holds on both outputs still ends cleanly: done",
        check_38(stand_in, folder),
    )
    .await;
    attempt(
        checks,
        "39: an installer that starts a child and hangs, told to give up, ends as stopped within a second and leaves neither program",
        check_39(stand_in, folder),
    )
    .await;
    attempt(
        checks,
        "40: a stop told before the install starts ends as stopped and the installer never ran",
        check_40(stand_in, folder),
    )
    .await;
    attempt(
        checks,
        "41: a sign-in that ends cleanly: done, exactly auth and login, input open, in a new empty folder that is gone afterwards",
        check_41(stand_in, folder),
    )
    .await;
    attempt(
        checks,
        "42: a sign-in that ends with code 1: failed",
        check_42(stand_in, folder),
    )
    .await;
    attempt(
        checks,
        "43: a sign-in path that is no program: not started",
        check_43(folder),
    )
    .await;
    attempt(
        checks,
        "44: a sign-in that starts a child and hangs, told to give up, ends as stopped within a second, leaves neither program, and its folder is gone",
        check_44(stand_in, folder),
    )
    .await;
    attempt(
        checks,
        "45: a sign-in that prints far more than a pipe holds on both outputs still ends cleanly: done",
        check_45(stand_in, folder),
    )
    .await;
    attempt(
        checks,
        "46: with a model and an effort chosen the stand-in program is started with --model and --effort and those values",
        check_46(stand_in, folder),
    )
    .await;
    attempt(
        checks,
        "47: with none chosen and BLANK_CLAUDE_MODEL unset it gets neither",
        check_47(stand_in, folder),
    )
    .await;
    attempt(
        checks,
        "48: with none chosen and BLANK_CLAUDE_MODEL set it gets --model from the variable",
        check_48(stand_in, folder),
    )
    .await;
    attempt(
        checks,
        "49: a stored model wins over BLANK_CLAUDE_MODEL",
        check_49(stand_in, folder),
    )
    .await;
    Ok(())
}

/// Makes another name for the stand-in program in the throwaway folder, so that a check
/// can start it in a different way.
fn linked(stand_in: &Path, folder: &Path, name: &str) -> Checked<PathBuf> {
    let path = folder.join(name);
    std::fs::hard_link(stand_in, &path)?;
    Ok(path)
}

/// What a stop while the program was starting left for the next check to look at.
struct AfterStop {
    /// The session that was told to stop while the program was starting.
    session: Session,
    /// The process id of the program that was starting.
    pid: u32,
}

/// The start a check gives the adapter, with the stand-in as the program.
fn launch(stand_in: &Path, folder: &Path, briefing: &str) -> Start {
    Start {
        session: None,
        tools: Some(Tools {
            url: TOOLS_URL.to_string(),
            secret: TOOLS_SECRET.to_string(),
        }),
        folder: Some(folder.to_path_buf()),
        briefing: briefing.to_string(),
        program: Some(stand_in.to_path_buf()),
        model: None,
        effort: None,
    }
}

/// Opens a session with Claude Code through the adapter.
fn opened(start: Start) -> Checked<Session> {
    blank_agent::open(blank_agent::CLAUDE, start)
        .ok_or_else(|| Problem("the adapter did not open a Claude session".to_string()))
}

/// Hands the session one request and reads everything it tells up to the ending.
async fn turn_events(session: &mut Session, said: &str, view: &str) -> Checked<Vec<Event>> {
    if !session.turn(TurnInput {
        said: said.to_string(),
        context: r#"[{"kind": "today"}]"#.to_string(),
        view: view.to_string(),
    }) {
        return Err(Problem("the session did not take a request".to_string()));
    }
    collect_until_ended(session).await
}

/// Reads what the session tells until a request ends.
async fn collect_until_ended(session: &mut Session) -> Checked<Vec<Event>> {
    let events = tokio::time::timeout(REQUEST_WAIT, async {
        let mut events = Vec::new();
        while let Some(event) = session.next().await {
            let over = matches!(event, Event::Ended(_));
            events.push(event);
            if over {
                break;
            }
        }
        events
    })
    .await
    .map_err(|_| Problem("a request took too long to end".to_string()))?;
    Ok(events)
}

/// The one ending in the events a request told.
fn only_ending(events: &[Event]) -> Checked<Ending> {
    let mut endings = events.iter().filter_map(|event| match event {
        Event::Ended(ending) => Some(ending.clone()),
        _ => None,
    });
    let ending = endings
        .next()
        .ok_or_else(|| Problem("the request had no ending".to_string()))?;
    if endings.next().is_some() {
        return Err(Problem("the request had more than one ending".to_string()));
    }
    Ok(ending)
}

/// The names the session was told while a request went on.
fn names(events: &[Event]) -> Vec<String> {
    events
        .iter()
        .filter_map(|event| match event {
            Event::Named(name) => Some(name.clone()),
            _ => None,
        })
        .collect()
}

/// The activities the session was told while a request went on.
fn activities(events: &[Event]) -> Vec<String> {
    events
        .iter()
        .filter_map(|event| match event {
            Event::Activity(activity) => Some(activity.clone()),
            _ => None,
        })
        .collect()
}

/// The report the stand-in completes a `report` request with.
fn report_of(ending: &Ending) -> Checked<Value> {
    if ending.how != How::Completed || !ending.reusable {
        return Err(Problem("the report request did not complete".to_string()));
    }
    let words = ending
        .words
        .as_deref()
        .ok_or_else(|| Problem("the report request said no words".to_string()))?;
    Ok(serde_json::from_str::<Value>(words)?)
}

/// The environment a stand-in reported.
fn reported_env(report: &Value) -> Checked<BTreeMap<String, String>> {
    let object = report
        .get("env")
        .and_then(Value::as_object)
        .ok_or_else(|| Problem("the report has no environment".to_string()))?;
    let mut env = BTreeMap::new();
    for (name, value) in object {
        let value = value
            .as_str()
            .ok_or_else(|| Problem("an environment value is not text".to_string()))?;
        env.insert(name.clone(), value.to_string());
    }
    Ok(env)
}

/// The arguments a stand-in reported.
fn reported_args(report: &Value) -> Checked<Vec<String>> {
    let args = report
        .get("args")
        .and_then(Value::as_array)
        .ok_or_else(|| Problem("the report has no arguments".to_string()))?;
    let mut strings = Vec::new();
    for value in args {
        let value = value
            .as_str()
            .ok_or_else(|| Problem("an argument is not text".to_string()))?;
        strings.push(value.to_string());
    }
    Ok(strings)
}

async fn check_1(stand_in: &Path, folder: &Path) -> Checked<bool> {
    let mut session = opened(launch(stand_in, folder, ""))?;
    let events = turn_events(&mut session, "stand-in: say All done.", "").await?;
    let ending = only_ending(&events)?;
    let told = names(&events);
    Ok(ending.how == How::Completed
        && ending.words.as_deref() == Some("All done.")
        && ending.reusable
        && told.len() == 1
        && !told[0].is_empty()
        && session.is_open())
}

async fn check_2(stand_in: &Path, folder: &Path) -> Checked<bool> {
    let given = folder.join("given-folder");
    let briefing = "You help with lists.";
    let mut session = opened(launch(stand_in, &given, briefing))?;
    let events = turn_events(&mut session, "stand-in: report", "").await?;
    let ending = only_ending(&events)?;
    let report = report_of(&ending)?;

    let mut expected: Vec<String> = [
        "-p",
        "--output-format",
        "stream-json",
        "--input-format",
        "stream-json",
        "--verbose",
        "--tools",
        "",
        "--strict-mcp-config",
        "--setting-sources",
        "",
        "--disable-slash-commands",
        "--permission-prompts",
        "none",
        "--allowedTools",
        "mcp__blank__*",
        "--system-prompt",
        briefing,
    ]
    .into_iter()
    .map(str::to_string)
    .collect();
    if let Some(model) = std::env::var_os("BLANK_CLAUDE_MODEL").filter(|model| !model.is_empty()) {
        expected.push("--model".to_string());
        expected.push(model.to_string_lossy().into_owned());
    }
    let args = reported_args(&report)?;
    if args != expected {
        return Ok(false);
    }

    let cwd = report
        .get("cwd")
        .and_then(Value::as_str)
        .unwrap_or_default();
    let actual = std::fs::canonicalize(cwd).unwrap_or_else(|_| PathBuf::from(cwd));
    let wanted = std::fs::canonicalize(&given).unwrap_or_else(|_| given.clone());
    if actual != wanted {
        return Ok(false);
    }

    if args.iter().any(|argument| argument.contains(TOOLS_SECRET)) {
        return Ok(false);
    }
    let env = reported_env(&report)?;
    Ok(!env
        .iter()
        .any(|(name, value)| name.contains(TOOLS_SECRET) || value.contains(TOOLS_SECRET)))
}

async fn check_3(stand_in: &Path, _folder: &Path) -> Checked<bool> {
    let mut command = std::process::Command::new(stand_in);
    command.arg("--env-check");
    for name in REMOVED {
        command.env(name, format!("marker-for-{name}"));
    }
    command.env("BLANK_CLAUDE_CHECK_KEEP", "left alone");
    command.env("BLANK_CLAUDE_CHECK_KEEP_TOO", "also left alone");
    let status = command.status()?;
    Ok(status.success())
}

async fn check_4(stand_in: &Path, folder: &Path) -> Checked<bool> {
    let mut session = opened(launch(stand_in, folder, ""))?;
    let events = turn_events(&mut session, "stand-in: report", "").await?;
    let ending = only_ending(&events)?;
    let report = report_of(&ending)?;
    let control = report
        .get("mcp")
        .and_then(Value::as_array)
        .ok_or_else(|| Problem("the report has no tool lines".to_string()))?;
    let servers = control.iter().find_map(|request| {
        (request.get("subtype").and_then(Value::as_str) == Some("mcp_set_servers"))
            .then(|| request.pointer("/servers/blank"))
            .flatten()
    });
    let Some(blank) = servers else {
        return Ok(false);
    };
    let authorization = format!("Bearer {TOOLS_SECRET}");
    Ok(blank.get("type").and_then(Value::as_str) == Some("http")
        && blank.get("url").and_then(Value::as_str) == Some(TOOLS_URL)
        && blank
            .pointer("/headers/Authorization")
            .and_then(Value::as_str)
            == Some(authorization.as_str()))
}

async fn check_5(stand_in: &Path, folder: &Path) -> Checked<bool> {
    let mut session = opened(launch(stand_in, folder, ""))?;
    let first = turn_events(&mut session, "stand-in: report", "").await?;
    let first_ending = only_ending(&first)?;
    let first_report = report_of(&first_ending)?;
    let first_names = names(&first);
    if first_names.len() != 1 {
        return Ok(false);
    }
    let second = turn_events(&mut session, "stand-in: report", "").await?;
    let second_ending = only_ending(&second)?;
    let second_report = report_of(&second_ending)?;
    Ok(names(&second).is_empty()
        && first_names[0]
            == first_report
                .get("session_id")
                .and_then(Value::as_str)
                .unwrap_or_default()
        && first_report.get("pid") == second_report.get("pid")
        && first_report.get("session_id") == second_report.get("session_id"))
}

async fn check_6(stand_in: &Path, folder: &Path) -> Checked<bool> {
    let mut session = opened(launch(stand_in, folder, ""))?;
    let plain = turn_events(&mut session, "What is due?", "").await?;
    let plain_ending = only_ending(&plain)?;
    let blank_view = turn_events(&mut session, "See this", "   \n\t ").await?;
    let blank_ending = only_ending(&blank_view)?;
    let view = "  The jobs list\nRow one  \n\n";
    let with_view = turn_events(&mut session, "What is due?", view).await?;
    let view_ending = only_ending(&with_view)?;
    Ok(plain_ending.how == How::Completed
        && plain_ending.words.as_deref() == Some("What is due?")
        && blank_ending.how == How::Completed
        && blank_ending.words.as_deref() == Some("See this")
        && view_ending.how == How::Completed
        && view_ending.words.as_deref()
            == Some("The jobs list\nRow one\n\nThe person typed:\nWhat is due?"))
}

async fn check_7(stand_in: &Path, folder: &Path) -> Checked<bool> {
    let mut session = opened(launch(stand_in, folder, ""))?;
    let events = turn_events(&mut session, "stand-in: tool", "").await?;
    let ending = only_ending(&events)?;
    let told = activities(&events);
    Ok(ending.how == How::Completed
        && ending.words.as_deref() == Some("Tool finished.")
        && ending.reusable
        && told == ["think", "think"]
        && matches!(events.first(), Some(Event::Activity(activity)) if activity == "think"))
}

async fn check_8(stand_in: &Path, folder: &Path) -> Checked<bool> {
    let mut session = opened(launch(stand_in, folder, ""))?;
    if !session.turn(TurnInput {
        said: "stand-in: wait".to_string(),
        context: "[]".to_string(),
        view: String::new(),
    }) {
        return Ok(false);
    }
    let started = tokio::time::timeout(REQUEST_WAIT, async {
        while let Some(event) = session.next().await {
            if matches!(&event, Event::Activity(activity) if activity == "think") {
                return true;
            }
        }
        false
    })
    .await
    .map_err(|_| Problem("the waiting request never started".to_string()))?;
    if !started || !session.interrupt() {
        return Ok(false);
    }
    let mut events = vec![Event::Activity("think".to_string())];
    events.extend(collect_until_ended(&mut session).await?);
    let ending = only_ending(&events)?;
    if ending.how != How::Stopped || ending.words.is_some() || !ending.reusable {
        return Ok(false);
    }
    let next = turn_events(&mut session, "After the stop", "").await?;
    let next_ending = only_ending(&next)?;
    Ok(next_ending.how == How::Completed
        && next_ending.words.as_deref() == Some("After the stop")
        && next_ending.reusable)
}

async fn check_9(stand_in: &Path, folder: &Path) -> Checked<bool> {
    let mut session = opened(launch(stand_in, folder, ""))?;
    let events = turn_events(&mut session, "stand-in: other-result", "").await?;
    let ending = only_ending(&events)?;
    Ok(ending.how == How::Completed
        && ending.words.as_deref() == Some("Right one.")
        && ending.reusable)
}

async fn check_10(stand_in: &Path, folder: &Path) -> Checked<bool> {
    let mut session = opened(launch(stand_in, folder, ""))?;
    let events = turn_events(&mut session, "stand-in: die", "").await?;
    let ending = only_ending(&events)?;
    Ok(ending.how == How::Failed(TurnFailure::Agent)
        && ending.words.as_deref() == Some("Claude Code stopped before it finished.")
        && !ending.reusable
        && !session.is_open())
}

async fn check_11(stand_in: &Path, folder: &Path) -> Checked<bool> {
    let mut session = opened(launch(stand_in, folder, ""))?;
    let events = turn_events(&mut session, "stand-in: exit-after", "").await?;
    let ending = only_ending(&events)?;
    if ending.how != How::Completed
        || ending.words.as_deref() != Some("Goodbye.")
        || !ending.reusable
    {
        return Ok(false);
    }
    let deadline = tokio::time::Instant::now() + Duration::from_secs(5);
    while session.is_open() && tokio::time::Instant::now() < deadline {
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    Ok(!session.is_open())
}

async fn check_12(stand_in: &Path, folder: &Path) -> Checked<bool> {
    let mut start = launch(stand_in, folder, "");
    start.session = Some("kept-session".to_string());
    let mut session = opened(start)?;
    let events = turn_events(&mut session, "stand-in: report", "").await?;
    let ending = only_ending(&events)?;
    let report = report_of(&ending)?;
    let args = reported_args(&report)?;
    let resumed = args.len() >= 2
        && args[args.len() - 2] == "--resume"
        && args[args.len() - 1] == "kept-session";
    Ok(resumed
        && names(&events).is_empty()
        && ending.how == How::Completed
        && ending.reusable
        && report.get("session_id").and_then(Value::as_str) == Some("kept-session")
        && report.get("resume").and_then(Value::as_str) == Some("kept-session"))
}

async fn check_13(stand_in: &Path, folder: &Path) -> Checked<bool> {
    let mut start = launch(stand_in, folder, "");
    start.session = Some("gone-session".to_string());
    let mut session = opened(start)?;
    let events = turn_events(&mut session, "stand-in: report", "").await?;
    let ending = only_ending(&events)?;
    let report = report_of(&ending)?;
    let args = reported_args(&report)?;
    let told = names(&events);
    let session_id = report
        .get("session_id")
        .and_then(Value::as_str)
        .unwrap_or_default();
    Ok(ending.how == How::Completed
        && ending.reusable
        && told.len() == 1
        && told[0] == session_id
        && !told[0].is_empty()
        && told[0] != "gone-session"
        && !args.iter().any(|argument| argument == "--resume")
        && report.get("resume").is_some_and(Value::is_null))
}

async fn check_14(stand_in: &Path, folder: &Path) -> Checked<bool> {
    let mut start = launch(stand_in, folder, "");
    start.session = Some("silent-session".to_string());
    let mut session = opened(start)?;
    let events = turn_events(&mut session, "Hello after the wait", "").await?;
    let ending = only_ending(&events)?;
    let told = names(&events);
    Ok(ending.how == How::Completed
        && ending.words.as_deref() == Some("Hello after the wait")
        && ending.reusable
        && told.len() == 1
        && !told[0].is_empty()
        && told[0] != "silent-session")
}

async fn check_15(stand_in: &Path, folder: &Path) -> Checked<bool> {
    let mut start = launch(stand_in, folder, "");
    start.program = Some(folder.join("no-such-claude-program"));
    let mut session = opened(start)?;
    let events = turn_events(&mut session, "Hello", "").await?;
    let ending = only_ending(&events)?;
    Ok(ending.how == How::Failed(TurnFailure::NotInstalled)
        && ending.words.as_deref() == Some("Claude Code is not installed on this computer.")
        && !ending.reusable
        && !session.is_open())
}

async fn check_16(stand_in: &Path, folder: &Path) -> Checked<bool> {
    let mut session = opened(launch(stand_in, folder, "stand-in: not-signed-in"))?;
    let events = turn_events(&mut session, "Hello", "").await?;
    let ending = only_ending(&events)?;
    Ok(ending.how == How::Failed(TurnFailure::NotSignedIn)
        && ending.words.as_deref() == Some("Claude Code is not signed in on this computer.")
        && !ending.reusable
        && !session.is_open())
}

async fn check_17(stand_in: &Path, folder: &Path) -> Checked<bool> {
    let mut session = opened(launch(stand_in, folder, ""))?;
    let events = turn_events(&mut session, "stand-in: auth-fail", "").await?;
    let ending = only_ending(&events)?;
    Ok(ending.how == How::Failed(TurnFailure::NotSignedIn)
        && ending.words.as_deref() == Some("Not logged in · Please run /login")
        && !ending.reusable
        && !session.is_open())
}

async fn check_18(stand_in: &Path, folder: &Path) -> Checked<bool> {
    let mut session = opened(launch(stand_in, folder, ""))?;
    let events = turn_events(&mut session, "stand-in: rate-limit", "").await?;
    let ending = only_ending(&events)?;
    if ending.how != How::Failed(TurnFailure::Limit)
        || ending.words.as_deref() != Some("You've hit your limit · resets 3pm (UTC)")
        || !ending.reusable
        || !session.is_open()
    {
        return Ok(false);
    }
    let next = turn_events(&mut session, "Now it works", "").await?;
    let next_ending = only_ending(&next)?;
    Ok(next_ending.how == How::Completed
        && next_ending.words.as_deref() == Some("Now it works")
        && next_ending.reusable)
}

async fn check_19(stand_in: &Path, folder: &Path) -> Checked<bool> {
    let mut session = opened(launch(stand_in, folder, ""))?;
    let events = turn_events(&mut session, "stand-in: agent-fail", "").await?;
    let ending = only_ending(&events)?;
    if ending.how != How::Failed(TurnFailure::Agent)
        || ending.words.as_deref() != Some("Something broke.")
        || !ending.reusable
        || !session.is_open()
    {
        return Ok(false);
    }
    let empty = turn_events(&mut session, "stand-in: agent-fail-empty", "").await?;
    let empty_ending = only_ending(&empty)?;
    Ok(empty_ending.how == How::Failed(TurnFailure::Agent)
        && empty_ending.words.as_deref() == Some("Claude Code could not do this.")
        && empty_ending.reusable)
}

async fn check_20(stand_in: &Path, folder: &Path) -> Checked<bool> {
    let mut session = opened(launch(stand_in, folder, "stand-in: tools-unreachable"))?;
    let events = turn_events(&mut session, "Hello", "").await?;
    let ending = only_ending(&events)?;
    Ok(ending.how == How::Failed(TurnFailure::Agent)
        && ending.words.as_deref() == Some("Claude Code could not reach Blank's tools.")
        && !ending.reusable
        && !session.is_open())
}

async fn check_21(stand_in: &Path, folder: &Path, after: &mut Option<AfterStop>) -> Checked<bool> {
    let slow_folder = folder.join("slow-start");
    let mut session = opened(launch(stand_in, &slow_folder, "stand-in: slow-start"))?;
    if !session.turn(TurnInput {
        said: "Late request".to_string(),
        context: "[]".to_string(),
        view: String::new(),
    }) {
        return Ok(false);
    }
    let began = slow_folder.join(SLOW_START_BEGAN);
    let deadline = tokio::time::Instant::now() + Duration::from_secs(5);
    while !began.is_file() && tokio::time::Instant::now() < deadline {
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    let Some(pid) = std::fs::read_to_string(&began)
        .ok()
        .and_then(|text| text.trim().parse::<u32>().ok())
    else {
        return Ok(false);
    };
    let at = tokio::time::Instant::now();
    if !session.interrupt() {
        return Ok(false);
    }
    let events =
        match tokio::time::timeout(Duration::from_secs(1), collect_until_ended(&mut session)).await
        {
            Ok(events) => events?,
            Err(_) => {
                *after = Some(AfterStop { session, pid });
                return Ok(false);
            }
        };
    let elapsed = at.elapsed();
    let ending = only_ending(&events)?;
    let ok = ending.how == How::Stopped
        && ending.words.is_none()
        && elapsed < Duration::from_secs(1)
        && !slow_folder.join(SLOW_START_REQUEST).exists();
    *after = Some(AfterStop { session, pid });
    Ok(ok)
}

async fn check_22(after: &mut Option<AfterStop>) -> Checked<bool> {
    let Some(state) = after.take() else {
        return Ok(false);
    };
    Ok(!state.session.is_open() && !process_alive(state.pid)?)
}

/// Whether a process with this id is still there.
fn process_alive(pid: u32) -> Checked<bool> {
    let output = std::process::Command::new("ps")
        .args(["-p", &pid.to_string(), "-o", "pid="])
        .output()?;
    Ok(!String::from_utf8_lossy(&output.stdout).trim().is_empty())
}

async fn check_23(stand_in: &Path) -> Checked<bool> {
    let output = std::process::Command::new("ps")
        .args(["-axo", "pid=,command="])
        .output()?;
    let listing = String::from_utf8_lossy(&output.stdout);
    let program = stand_in.to_string_lossy();
    let live = listing
        .lines()
        .any(|line| line.contains(program.as_ref()) && line.contains(" -p "));
    Ok(!live)
}

async fn check_24() -> Checked<bool> {
    let scripted = blank_agent::standing(blank_agent::SCRIPTED, None);
    let unknown = blank_agent::standing("not-an-adapter-blank-knows", None);
    Ok(scripted
        == Some(AiStanding {
            adapter: "scripted".to_string(),
            name: "Stand-in".to_string(),
            state: AiState::Ready,
            version: None,
            sign_in: None,
            setup_page: None,
        })
        && unknown.is_none())
}

async fn check_25(stand_in: &Path) -> Checked<bool> {
    let standing = blank_agent::standing(blank_agent::CLAUDE, Some(stand_in));
    Ok(standing
        == Some(AiStanding {
            adapter: "claude".to_string(),
            name: "Claude Code".to_string(),
            state: AiState::Ready,
            version: Some("2.1.348".to_string()),
            sign_in: Some("claude auth login".to_string()),
            setup_page: Some("https://code.claude.com/docs/en/setup".to_string()),
        }))
}

async fn check_26(stand_in: &Path, folder: &Path) -> Checked<bool> {
    let program = linked(stand_in, folder, "claude-stand-in-not-signed-in")?;
    let standing = blank_agent::standing(blank_agent::CLAUDE, Some(&program));
    Ok(standing
        == Some(AiStanding {
            adapter: "claude".to_string(),
            name: "Claude Code".to_string(),
            state: AiState::NotSignedIn,
            version: Some("2.1.348".to_string()),
            sign_in: Some("claude auth login".to_string()),
            setup_page: Some("https://code.claude.com/docs/en/setup".to_string()),
        }))
}

async fn check_27(folder: &Path) -> Checked<bool> {
    let program = folder.join("no-such-claude-program");
    let standing = blank_agent::standing(blank_agent::CLAUDE, Some(&program));
    Ok(standing
        == Some(AiStanding {
            adapter: "claude".to_string(),
            name: "Claude Code".to_string(),
            state: AiState::NotInstalled,
            version: None,
            sign_in: Some("claude auth login".to_string()),
            setup_page: Some("https://code.claude.com/docs/en/setup".to_string()),
        }))
}

async fn check_28(stand_in: &Path, folder: &Path) -> Checked<bool> {
    let program = linked(stand_in, folder, "claude-stand-in-garbled")?;
    let standing = blank_agent::standing(blank_agent::CLAUDE, Some(&program));
    Ok(standing
        == Some(AiStanding {
            adapter: "claude".to_string(),
            name: "Claude Code".to_string(),
            state: AiState::Unknown,
            version: Some("2.1.348".to_string()),
            sign_in: Some("claude auth login".to_string()),
            setup_page: Some("https://code.claude.com/docs/en/setup".to_string()),
        }))
}

async fn check_29(stand_in: &Path, folder: &Path) -> Checked<bool> {
    let program = linked(stand_in, folder, "claude-stand-in-no-version")?;
    let standing = blank_agent::standing(blank_agent::CLAUDE, Some(&program));
    Ok(standing
        == Some(AiStanding {
            adapter: "claude".to_string(),
            name: "Claude Code".to_string(),
            state: AiState::Ready,
            version: None,
            sign_in: Some("claude auth login".to_string()),
            setup_page: Some("https://code.claude.com/docs/en/setup".to_string()),
        }))
}

async fn check_30(
    folder: &Path,
    hang_look: &mut Option<std::thread::JoinHandle<Option<AiStanding>>>,
) -> Checked<bool> {
    let Some(handle) = hang_look.take() else {
        return Ok(false);
    };
    let deadline = tokio::time::Instant::now() + Duration::from_secs(12);
    while !handle.is_finished() && tokio::time::Instant::now() < deadline {
        tokio::time::sleep(Duration::from_millis(25)).await;
    }
    if !handle.is_finished() {
        *hang_look = Some(handle);
        return Ok(false);
    }
    let standing = handle
        .join()
        .map_err(|_| Problem("the look at the hanging program broke down".to_string()))?;
    let Some(pid) = std::fs::read_to_string(folder.join(HANG_AUTH_PID))
        .ok()
        .and_then(|text| text.trim().parse::<u32>().ok())
    else {
        return Ok(false);
    };
    Ok(standing
        == Some(AiStanding {
            adapter: "claude".to_string(),
            name: "Claude Code".to_string(),
            state: AiState::Unknown,
            version: Some("2.1.348".to_string()),
            sign_in: Some("claude auth login".to_string()),
            setup_page: Some("https://code.claude.com/docs/en/setup".to_string()),
        })
        && !process_alive(pid)?)
}

async fn check_31(stand_in: &Path) -> Checked<bool> {
    let Some(standing) = blank_agent::standing(blank_agent::CLAUDE, Some(stand_in)) else {
        return Ok(false);
    };
    let printed = format!("{standing:?}");
    Ok(standing.version.as_deref() == Some("2.1.348")
        && !MADE_UP_VALUES.iter().any(|value| printed.contains(value)))
}

async fn check_32(stand_in: &Path, folder: &Path) -> Checked<bool> {
    let ready = blank_agent::standing(blank_agent::CLAUDE, Some(stand_in));
    let program = linked(stand_in, folder, "claude-stand-in-not-signed-in-again")?;
    let signed_out = blank_agent::standing(blank_agent::CLAUDE, Some(&program));
    let missing = blank_agent::standing(
        blank_agent::CLAUDE,
        Some(&folder.join("no-such-claude-program")),
    );
    let scripted = blank_agent::standing(blank_agent::SCRIPTED, None);
    let told = |standing: &Option<AiStanding>| {
        standing.as_ref().is_some_and(|standing| {
            standing.sign_in.as_deref() == Some("claude auth login")
                && standing.setup_page.as_deref() == Some("https://code.claude.com/docs/en/setup")
        })
    };
    Ok(told(&ready)
        && told(&signed_out)
        && told(&missing)
        && scripted
            .is_some_and(|standing| standing.sign_in.is_none() && standing.setup_page.is_none()))
}

async fn check_33(stand_in: &Path, folder: &Path) -> Checked<bool> {
    let give_up_folder = folder.join("give-up");
    std::fs::create_dir_all(&give_up_folder)?;
    let program = linked(stand_in, &give_up_folder, "claude-stand-in-hang")?;
    let stop = blank_agent::LookStop::new();
    let told = stop.clone();
    let look = std::thread::spawn(move || {
        blank_agent::standing_until(blank_agent::CLAUDE, Some(&program), &told)
    });
    let pid_file = give_up_folder.join(HANG_AUTH_PID);
    let deadline = tokio::time::Instant::now() + Duration::from_secs(5);
    while !pid_file.is_file() && tokio::time::Instant::now() < deadline {
        tokio::time::sleep(Duration::from_millis(5)).await;
    }
    let Some(pid) = std::fs::read_to_string(&pid_file)
        .ok()
        .and_then(|text| text.trim().parse::<u32>().ok())
    else {
        stop.stop();
        let _ = look.join();
        return Ok(false);
    };
    let at = Instant::now();
    stop.stop();
    let ended = look
        .join()
        .map_err(|_| Problem("the look at the hanging program broke down".to_string()))?;
    let elapsed = at.elapsed();
    Ok(ended.is_none() && elapsed < Duration::from_secs(1) && !process_alive(pid)?)
}

async fn check_34(stand_in: &Path, folder: &Path, ran: &mut bool) -> Checked<bool> {
    *ran = true;
    let give_up_folder = folder.join(GIVE_UP_CHILD_FOLDER);
    std::fs::create_dir_all(&give_up_folder)?;
    let program = linked(stand_in, &give_up_folder, "claude-stand-in-hang-child")?;
    let stop = blank_agent::LookStop::new();
    let told = stop.clone();
    let look = std::thread::spawn(move || {
        blank_agent::standing_until(blank_agent::CLAUDE, Some(&program), &told)
    });
    let pid_file = give_up_folder.join(HANG_AUTH_PID);
    let deadline = tokio::time::Instant::now() + Duration::from_secs(5);
    while !pid_file.is_file() && tokio::time::Instant::now() < deadline {
        tokio::time::sleep(Duration::from_millis(5)).await;
    }
    let Some(pid) = std::fs::read_to_string(&pid_file)
        .ok()
        .and_then(|text| text.trim().parse::<u32>().ok())
    else {
        stop.stop();
        let _ = look.join();
        return Ok(false);
    };
    let at = Instant::now();
    stop.stop();
    let ended = look.join().map_err(|_| {
        Problem("the look at the program that starts a child broke down".to_string())
    })?;
    let elapsed = at.elapsed();
    let child = std::fs::read_to_string(give_up_folder.join(HANG_CHILD_PID))
        .ok()
        .and_then(|text| text.trim().parse::<u32>().ok());
    let Some(child) = child else {
        return Ok(false);
    };
    Ok(ended.is_none()
        && elapsed < Duration::from_secs(1)
        && !process_alive(pid)?
        && process_alive(child)?)
}

/// The file a stand-in writes its report to, next to itself.
fn sidecar(program: &Path) -> PathBuf {
    let mut name = program.as_os_str().to_os_string();
    name.push(".report");
    PathBuf::from(name)
}

/// The report a stand-in wrote next to itself, or `None` when it wrote none.
fn stand_in_report(program: &Path) -> Checked<Option<Value>> {
    match std::fs::read_to_string(sidecar(program)) {
        Ok(text) => Ok(Some(serde_json::from_str::<Value>(&text)?)),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(error.into()),
    }
}

/// Reads a process id a stand-in wrote to this file.
fn read_pid(file: &Path) -> Option<u32> {
    std::fs::read_to_string(file)
        .ok()
        .and_then(|text| text.trim().parse::<u32>().ok())
}

/// The name this program was started by, when it is text.
fn started_name() -> Option<String> {
    args_os().next().map(PathBuf::from).and_then(|program| {
        program
            .file_name()
            .and_then(|name| name.to_str())
            .map(str::to_string)
    })
}

/// Writes a JSON report next to `program` with its arguments, folder, environment and the
/// extra fields given, for a check to read.
fn write_report(program: &Path, extra: Value) -> std::io::Result<()> {
    let args: Vec<String> = args_os()
        .skip(1)
        .map(|argument| argument.to_string_lossy().into_owned())
        .collect();
    let mut env = serde_json::Map::new();
    for (name, value) in std::env::vars_os() {
        env.insert(
            name.to_string_lossy().into_owned(),
            Value::String(value.to_string_lossy().into_owned()),
        );
    }
    let cwd = std::env::current_dir()
        .map(|folder| folder.to_string_lossy().into_owned())
        .unwrap_or_default();
    let mut report = json!({
        "args": &args,
        "cwd": cwd,
        "env": Value::Object(env),
        "pid": std::process::id(),
    });
    if let (Some(fields), Some(extra)) = (report.as_object_mut(), extra.as_object()) {
        for (name, value) in extra {
            fields.insert(name.clone(), value.clone());
        }
    }
    std::fs::write(sidecar(program), report.to_string())
}

/// Prints about a megabyte on both outputs and says nothing else.
fn print_loud() {
    let block = vec![b'x'; 1024];
    let stdout = std::io::stdout();
    let mut out = stdout.lock();
    for _ in 0..1024 {
        let _ = out.write_all(&block);
    }
    let _ = out.flush();
    let stderr = std::io::stderr();
    let mut err = stderr.lock();
    for _ in 0..1024 {
        let _ = err.write_all(&block);
    }
    let _ = err.flush();
}

/// Whether this program's input is already at its end. Waits at most half a second so a
/// stand-in run with an open input pipe still ends.
fn stdin_is_at_end() -> bool {
    let (said, heard) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let mut byte = [0u8; 1];
        let read = std::io::stdin()
            .read(&mut byte)
            .map(|read| read == 0)
            .unwrap_or(false);
        let _ = said.send(read);
    });
    heard
        .recv_timeout(Duration::from_millis(500))
        .unwrap_or(false)
}

/// Writes the child's process id and its own next to `program`, then hangs with the child
/// until the group is ended.
fn hang_with_child(program: &Path, own_file: &str, child_file: &str) -> ExitCode {
    let folder = program.parent().unwrap_or_else(|| Path::new("."));
    if let Ok(child) = std::process::Command::new(program).arg("--hang").spawn() {
        let _ = std::fs::write(folder.join(child_file), child.id().to_string());
    }
    let _ = std::fs::write(folder.join(own_file), std::process::id().to_string());
    loop {
        std::thread::sleep(Duration::from_secs(60));
    }
}

/// Sleeps until it is ended, like a program that hangs.
fn hang_main() -> ExitCode {
    loop {
        std::thread::sleep(Duration::from_secs(60));
    }
}

/// The stand-in installer program. It is started under another name in the throwaway folder
/// with no arguments to choose how it behaves.
fn install_stand_in_main() -> ExitCode {
    let Some(program) = args_os().next().map(PathBuf::from) else {
        return ExitCode::FAILURE;
    };
    let name = program
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or_default()
        .to_string();
    if name.contains("loud") {
        print_loud();
        return ExitCode::SUCCESS;
    }
    if name.contains("fails") {
        return ExitCode::FAILURE;
    }
    if name.contains("hang-child") {
        return hang_with_child(&program, INSTALL_HANG_PID, INSTALL_HANG_CHILD_PID);
    }
    let at_end = stdin_is_at_end();
    let _ = write_report(&program, json!({"stdin_end": at_end}));
    ExitCode::SUCCESS
}

/// The stand-in Claude Code program for its own sign-in. It is started under another name in
/// the throwaway folder to choose how it behaves.
fn sign_in_stand_in_main() -> ExitCode {
    let Some(program) = args_os().next().map(PathBuf::from) else {
        return ExitCode::FAILURE;
    };
    let name = program
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or_default()
        .to_string();
    if name.contains("loud") {
        print_loud();
        return ExitCode::SUCCESS;
    }
    if name.contains("fails") {
        return ExitCode::FAILURE;
    }
    if name.contains("hang-child") {
        let _ = write_report(&program, json!({}));
        return hang_with_child(&program, SIGN_IN_HANG_PID, SIGN_IN_HANG_CHILD_PID);
    }
    let cwd_empty = std::fs::read_dir(".")
        .map(|mut entries| entries.next().is_none())
        .unwrap_or(false);
    let (said, heard) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let mut byte = [0u8; 1];
        let read = std::io::stdin()
            .read(&mut byte)
            .map(|read| read == 0)
            .unwrap_or(false);
        let _ = said.send(read);
    });
    println!("Open this made-up link: https://sign-in.invalid/made-up");
    println!("Then paste the code the page shows.");
    println!("Waiting for the browser to finish.");
    std::thread::sleep(Duration::from_millis(150));
    let input_open = heard.try_recv().is_err();
    let _ = write_report(
        &program,
        json!({"cwd_empty": cwd_empty, "input_open": input_open}),
    );
    ExitCode::SUCCESS
}

/// An installer that ends cleanly is done, really ran, and got no input.
async fn check_35(stand_in: &Path, folder: &Path) -> Checked<bool> {
    let installer = linked(stand_in, folder, "claude-install-ok")?;
    let stop = blank_agent::LookStop::new();
    let ended = blank_agent::install_until(blank_agent::CLAUDE, Some(&installer), &stop);
    let Some(report) = stand_in_report(&installer)? else {
        return Ok(false);
    };
    let args = reported_args(&report)?;
    Ok(ended == blank_agent::SetupEnd::Done
        && args.is_empty()
        && report.get("stdin_end").and_then(Value::as_bool) == Some(true))
}

/// An installer that ends with an error fails.
async fn check_36(stand_in: &Path, folder: &Path) -> Checked<bool> {
    let installer = linked(stand_in, folder, "claude-install-fails")?;
    let stop = blank_agent::LookStop::new();
    let ended = blank_agent::install_until(blank_agent::CLAUDE, Some(&installer), &stop);
    Ok(ended == blank_agent::SetupEnd::Failed)
}

/// An installer path that is no program is not started.
async fn check_37(folder: &Path) -> Checked<bool> {
    let installer = folder.join("no-such-installer-program");
    let stop = blank_agent::LookStop::new();
    let ended = blank_agent::install_until(blank_agent::CLAUDE, Some(&installer), &stop);
    Ok(ended == blank_agent::SetupEnd::NotStarted)
}

/// An installer that prints far more than a pipe holds on both outputs still ends cleanly.
async fn check_38(stand_in: &Path, folder: &Path) -> Checked<bool> {
    let installer = linked(stand_in, folder, "claude-install-loud")?;
    let stop = blank_agent::LookStop::new();
    let ended = blank_agent::install_until(blank_agent::CLAUDE, Some(&installer), &stop);
    Ok(ended == blank_agent::SetupEnd::Done)
}

/// An installer that starts a child and hangs, told to give up, stops within a second and
/// leaves neither program.
async fn check_39(stand_in: &Path, folder: &Path) -> Checked<bool> {
    let installer = linked(stand_in, folder, "claude-install-hang-child")?;
    let stop = blank_agent::LookStop::new();
    let told = stop.clone();
    let program = installer.clone();
    let install = std::thread::spawn(move || {
        blank_agent::install_until(blank_agent::CLAUDE, Some(&program), &told)
    });
    let pid_file = folder.join(INSTALL_HANG_PID);
    let deadline = tokio::time::Instant::now() + Duration::from_secs(5);
    while !pid_file.is_file() && tokio::time::Instant::now() < deadline {
        tokio::time::sleep(Duration::from_millis(5)).await;
    }
    let pid = read_pid(&pid_file);
    let child = read_pid(&folder.join(INSTALL_HANG_CHILD_PID));
    let (Some(pid), Some(child)) = (pid, child) else {
        stop.stop();
        let _ = install.join();
        return Ok(false);
    };
    let at = Instant::now();
    stop.stop();
    let ended = install
        .join()
        .map_err(|_| Problem("the install that hangs broke down".to_string()))?;
    let elapsed = at.elapsed();
    Ok(ended == blank_agent::SetupEnd::Stopped
        && elapsed < Duration::from_secs(1)
        && !process_alive(pid)?
        && !process_alive(child)?)
}

/// A stop told before the install starts ends as stopped and the installer never ran.
async fn check_40(stand_in: &Path, folder: &Path) -> Checked<bool> {
    let installer = linked(stand_in, folder, "claude-install-never")?;
    let stop = blank_agent::LookStop::new();
    stop.stop();
    let ended = blank_agent::install_until(blank_agent::CLAUDE, Some(&installer), &stop);
    Ok(ended == blank_agent::SetupEnd::Stopped && stand_in_report(&installer)?.is_none())
}

/// A sign-in that ends cleanly is done, given exactly `auth` and `login`, with its input still
/// open, in a new empty folder of its own that is gone afterwards.
async fn check_41(stand_in: &Path, folder: &Path) -> Checked<bool> {
    let program = linked(stand_in, folder, "claude-sign-in-ok")?;
    let stop = blank_agent::LookStop::new();
    let ended = blank_agent::sign_in_until(blank_agent::CLAUDE, Some(&program), &stop);
    let Some(report) = stand_in_report(&program)? else {
        return Ok(false);
    };
    let args = reported_args(&report)?;
    let cwd = PathBuf::from(
        report
            .get("cwd")
            .and_then(Value::as_str)
            .unwrap_or_default(),
    );
    let own = std::env::current_dir()?;
    let canonical =
        |path: &Path| std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
    Ok(ended == blank_agent::SetupEnd::Done
        && args.len() == 2
        && args[0] == "auth"
        && args[1] == "login"
        && report.get("input_open").and_then(Value::as_bool) == Some(true)
        && report.get("cwd_empty").and_then(Value::as_bool) == Some(true)
        && !cwd.as_os_str().is_empty()
        && canonical(&cwd) != canonical(folder)
        && canonical(&cwd) != canonical(&own)
        && !cwd.exists())
}

/// A sign-in that ends with code 1 fails.
async fn check_42(stand_in: &Path, folder: &Path) -> Checked<bool> {
    let program = linked(stand_in, folder, "claude-sign-in-fails")?;
    let stop = blank_agent::LookStop::new();
    let ended = blank_agent::sign_in_until(blank_agent::CLAUDE, Some(&program), &stop);
    Ok(ended == blank_agent::SetupEnd::Failed)
}

/// A sign-in path that is no program is not started.
async fn check_43(folder: &Path) -> Checked<bool> {
    let program = folder.join("no-such-sign-in-program");
    let stop = blank_agent::LookStop::new();
    let ended = blank_agent::sign_in_until(blank_agent::CLAUDE, Some(&program), &stop);
    Ok(ended == blank_agent::SetupEnd::NotStarted)
}

/// A sign-in that starts a child and hangs, told to give up, stops within a second, leaves
/// neither program, and its folder is gone.
async fn check_44(stand_in: &Path, folder: &Path) -> Checked<bool> {
    let program = linked(stand_in, folder, "claude-sign-in-hang-child")?;
    let stop = blank_agent::LookStop::new();
    let told = stop.clone();
    let started = program.clone();
    let sign_in = std::thread::spawn(move || {
        blank_agent::sign_in_until(blank_agent::CLAUDE, Some(&started), &told)
    });
    let pid_file = folder.join(SIGN_IN_HANG_PID);
    let deadline = tokio::time::Instant::now() + Duration::from_secs(5);
    while !pid_file.is_file() && tokio::time::Instant::now() < deadline {
        tokio::time::sleep(Duration::from_millis(5)).await;
    }
    let pid = read_pid(&pid_file);
    let child = read_pid(&folder.join(SIGN_IN_HANG_CHILD_PID));
    let (Some(pid), Some(child)) = (pid, child) else {
        stop.stop();
        let _ = sign_in.join();
        return Ok(false);
    };
    let Some(report) = stand_in_report(&program)? else {
        stop.stop();
        let _ = sign_in.join();
        return Ok(false);
    };
    let cwd = PathBuf::from(
        report
            .get("cwd")
            .and_then(Value::as_str)
            .unwrap_or_default(),
    );
    let at = Instant::now();
    stop.stop();
    let ended = sign_in
        .join()
        .map_err(|_| Problem("the sign-in that hangs broke down".to_string()))?;
    let elapsed = at.elapsed();
    Ok(ended == blank_agent::SetupEnd::Stopped
        && elapsed < Duration::from_secs(1)
        && !process_alive(pid)?
        && !process_alive(child)?
        && !cwd.as_os_str().is_empty()
        && !cwd.exists())
}

/// A sign-in that prints far more than a pipe holds on both outputs still ends cleanly.
async fn check_45(stand_in: &Path, folder: &Path) -> Checked<bool> {
    let program = linked(stand_in, folder, "claude-sign-in-loud")?;
    let stop = blank_agent::LookStop::new();
    let ended = blank_agent::sign_in_until(blank_agent::CLAUDE, Some(&program), &stop);
    Ok(ended == blank_agent::SetupEnd::Done)
}

/// The arguments every new request is started with, before any model, effort or resume.
fn base_args() -> Vec<String> {
    [
        "-p",
        "--output-format",
        "stream-json",
        "--input-format",
        "stream-json",
        "--verbose",
        "--tools",
        "",
        "--strict-mcp-config",
        "--setting-sources",
        "",
        "--disable-slash-commands",
        "--permission-prompts",
        "none",
        "--allowedTools",
        "mcp__blank__*",
    ]
    .into_iter()
    .map(str::to_string)
    .collect()
}

/// Runs one start in a child of its own with the given chosen model and effort and
/// environment model, and gives the stand-in's report.
fn args_report(
    stand_in: &Path,
    folder: &Path,
    model: Option<&str>,
    effort: Option<&str>,
    environment_model: Option<&str>,
) -> Checked<Value> {
    let program = std::env::current_exe()?;
    let mut command = std::process::Command::new(program);
    command
        .arg("--args-check")
        .arg(model.unwrap_or("-"))
        .arg(effort.unwrap_or("-"))
        .arg(stand_in)
        .arg(folder)
        .env_remove("BLANK_CLAUDE_MODEL");
    if let Some(environment_model) = environment_model {
        command.env("BLANK_CLAUDE_MODEL", environment_model);
    }
    let output = command.output()?;
    if !output.status.success() {
        return Err(Problem(
            "the arguments check child did not succeed".to_string(),
        ));
    }
    let text = String::from_utf8_lossy(&output.stdout);
    Ok(serde_json::from_str::<Value>(text.trim())?)
}

async fn check_46(stand_in: &Path, folder: &Path) -> Checked<bool> {
    let report = args_report(stand_in, folder, Some("opus"), Some("high"), None)?;
    let args = reported_args(&report)?;
    let mut expected = base_args();
    expected.extend(
        ["--model", "opus", "--effort", "high"]
            .into_iter()
            .map(str::to_string),
    );
    Ok(args == expected)
}

async fn check_47(stand_in: &Path, folder: &Path) -> Checked<bool> {
    let report = args_report(stand_in, folder, None, None, None)?;
    Ok(reported_args(&report)? == base_args())
}

async fn check_48(stand_in: &Path, folder: &Path) -> Checked<bool> {
    let report = args_report(stand_in, folder, None, None, Some("haiku"))?;
    let args = reported_args(&report)?;
    let mut expected = base_args();
    expected.extend(["--model", "haiku"].into_iter().map(str::to_string));
    Ok(args == expected)
}

async fn check_49(stand_in: &Path, folder: &Path) -> Checked<bool> {
    let report = args_report(stand_in, folder, Some("sonnet"), None, Some("haiku"))?;
    let args = reported_args(&report)?;
    let mut expected = base_args();
    expected.extend(["--model", "sonnet"].into_iter().map(str::to_string));
    Ok(args == expected)
}

/// The child that starts one session with the given model and effort and prints the
/// stand-in's report.
fn args_check_main() -> ExitCode {
    let arguments: Vec<String> = args_os()
        .skip(2)
        .map(|argument| argument.to_string_lossy().into_owned())
        .collect();
    if arguments.len() != 4 {
        return ExitCode::FAILURE;
    }
    let option = |text: &str| (text != "-").then(|| text.to_string());
    let start = Start {
        session: None,
        tools: None,
        folder: Some(PathBuf::from(&arguments[3])),
        briefing: String::new(),
        program: Some(PathBuf::from(&arguments[2])),
        model: option(&arguments[0]),
        effort: option(&arguments[1]),
    };
    let runtime = match tokio::runtime::Builder::new_current_thread()
        .enable_time()
        .build()
    {
        Ok(runtime) => runtime,
        Err(_) => return ExitCode::FAILURE,
    };
    let words = runtime.block_on(async {
        let mut session = blank_agent::open(blank_agent::CLAUDE, start)?;
        if !session.turn(TurnInput {
            said: "stand-in: report".to_string(),
            context: "[]".to_string(),
            view: String::new(),
        }) {
            return None;
        }
        let ending = tokio::time::timeout(REQUEST_WAIT, async {
            while let Some(event) = session.next().await {
                if let Event::Ended(ending) = event {
                    return Some(ending);
                }
            }
            None
        })
        .await
        .ok()
        .flatten()?;
        if ending.how != How::Completed {
            return None;
        }
        ending.words
    });
    match words {
        Some(words) => {
            println!("{words}");
            ExitCode::SUCCESS
        }
        None => ExitCode::FAILURE,
    }
}

/// Keeps the stand-in's output open for a while, then ends by itself. It prints nothing.
fn hold_open_main() -> ExitCode {
    std::thread::sleep(HOLD_OPEN);
    ExitCode::SUCCESS
}

/// The stand-in's answers to the commands that tell how Claude Code stands. It is started
/// under another name in the throwaway folder to choose how it answers.
fn probe_main() -> ExitCode {
    let argv: Vec<OsString> = args_os().collect();
    let argv0 = argv.first().map(PathBuf::from);
    let name = argv0
        .as_deref()
        .and_then(Path::file_name)
        .and_then(|name| name.to_str())
        .unwrap_or_default()
        .to_string();
    let command = argv
        .get(1)
        .and_then(|argument| argument.to_str())
        .unwrap_or_default();
    let not_signed_in = name.contains("not-signed-in");
    let garbled = name.contains("garbled");
    let hang = name.contains("hang");
    let hang_child = name.contains("hang-child");
    let no_version = name.contains("no-version");
    match command {
        "--version" => {
            if no_version {
                return ExitCode::FAILURE;
            }
            println!("2.1.348 (Claude Code)");
            ExitCode::SUCCESS
        }
        "auth" => {
            let folder = argv0.as_deref().and_then(Path::parent);
            if hang && !hang_child {
                if let Some(folder) = folder {
                    let _ =
                        std::fs::write(folder.join(HANG_AUTH_PID), std::process::id().to_string());
                }
                loop {
                    std::thread::sleep(Duration::from_secs(60));
                }
            }
            if hang_child
                && let Some(folder) = folder
                && let Some(program) = argv0.as_deref()
                && let Ok(child) = std::process::Command::new(program)
                    .arg("--hold-open")
                    .spawn()
            {
                let _ = std::fs::write(folder.join(HANG_CHILD_PID), child.id().to_string());
            }
            let stdout = std::io::stdout();
            let mut out = stdout.lock();
            if garbled {
                let _ = writeln!(out, "not JSON at all");
                let _ = out.flush();
                return ExitCode::SUCCESS;
            }
            let logged_in = !not_signed_in;
            let answer = json!({
                "loggedIn": logged_in,
                "authMethod": "oauth_token",
                "apiProvider": "firstParty",
                "email": "person@example.com",
                "orgId": "org-example",
                "orgName": "Example Org",
                "subscriptionType": "max",
                "cwd": "/Users/person/example-project",
            });
            let _ = writeln!(out, "{answer}");
            let _ = out.flush();
            if hang_child {
                if let Some(folder) = folder {
                    let _ =
                        std::fs::write(folder.join(HANG_AUTH_PID), std::process::id().to_string());
                }
                loop {
                    std::thread::sleep(Duration::from_secs(60));
                }
            }
            if logged_in {
                ExitCode::SUCCESS
            } else {
                ExitCode::FAILURE
            }
        }
        _ => ExitCode::FAILURE,
    }
}

/// Runs a small check of the inherited environment in a child started with marked variables.
fn env_child_main() -> ExitCode {
    let stand_in = match std::env::current_exe() {
        Ok(program) => program,
        Err(_) => return ExitCode::FAILURE,
    };
    let folder = throwaway("claude_env_child");
    let runtime = match tokio::runtime::Builder::new_current_thread()
        .enable_time()
        .build()
    {
        Ok(runtime) => runtime,
        Err(_) => return ExitCode::FAILURE,
    };
    let result = runtime.block_on(env_child_work(&stand_in, &folder));
    drop(runtime);
    if folder.exists() {
        let _ = std::fs::remove_dir_all(&folder);
    }
    match result {
        Ok(true) => ExitCode::SUCCESS,
        Ok(false) => {
            eprintln!("the environment the program got was not the one expected");
            ExitCode::FAILURE
        }
        Err(_) => ExitCode::FAILURE,
    }
}

async fn env_child_work(stand_in: &Path, folder: &Path) -> Checked<bool> {
    for name in REMOVED {
        if std::env::var_os(name).is_none() {
            return Ok(false);
        }
    }
    let mut expected = BTreeMap::new();
    for (name, value) in std::env::vars_os() {
        expected.insert(
            name.to_string_lossy().into_owned(),
            value.to_string_lossy().into_owned(),
        );
    }
    for name in REMOVED {
        expected.remove(*name);
    }
    std::fs::create_dir_all(folder)?;
    let installer = linked(stand_in, folder, "claude-install-env")?;
    let stop = blank_agent::LookStop::new();
    if blank_agent::install_until(blank_agent::CLAUDE, Some(&installer), &stop)
        != blank_agent::SetupEnd::Done
    {
        return Ok(false);
    }
    let Some(install_report) = stand_in_report(&installer)? else {
        return Ok(false);
    };
    if reported_env(&install_report)? != expected {
        return Ok(false);
    }
    let sign_in_program = linked(stand_in, folder, "claude-sign-in-env")?;
    if blank_agent::sign_in_until(blank_agent::CLAUDE, Some(&sign_in_program), &stop)
        != blank_agent::SetupEnd::Done
    {
        return Ok(false);
    }
    let Some(sign_in_report) = stand_in_report(&sign_in_program)? else {
        return Ok(false);
    };
    if reported_env(&sign_in_report)? != expected {
        return Ok(false);
    }
    let mut session = opened(launch(stand_in, folder, ""))?;
    let events = turn_events(&mut session, "stand-in: report", "").await?;
    let ending = only_ending(&events)?;
    let report = report_of(&ending)?;
    let actual = reported_env(&report)?;
    drop(session);
    tokio::time::sleep(Duration::from_millis(100)).await;
    Ok(actual == expected)
}

/// A throwaway folder path under the system's temporary folder.
fn throwaway(tag: &str) -> PathBuf {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_nanos())
        .unwrap_or(0);
    std::env::temp_dir().join(format!("blank_agent_{tag}_{}_{nanos}", std::process::id()))
}

/// Gets the value of an argument such as `--resume` that takes one value after it.
fn flag_value(args: &[String], flag: &str) -> Option<String> {
    args.iter()
        .position(|argument| argument == flag)
        .and_then(|at| args.get(at + 1))
        .cloned()
}

/// Writes one JSON line to the stand-in's output.
fn write_line(out: &mut impl Write, line: &Value) {
    let _ = writeln!(out, "{line}");
    let _ = out.flush();
}

/// Reads the next JSON line from the stand-in's input.
fn read_line(input: &mut impl BufRead) -> Option<Value> {
    let mut line = String::new();
    loop {
        line.clear();
        match input.read_line(&mut line) {
            Ok(0) | Err(_) => return None,
            Ok(_) => {
                if let Ok(value) = serde_json::from_str::<Value>(line.trim()) {
                    return Some(value);
                }
            }
        }
    }
}

/// Writes a lifecycle line for a prompt.
fn lifecycle(out: &mut impl Write, uuid: &str, state: &str, session_id: &str) {
    write_line(
        out,
        &json!({
            "type": "command_lifecycle",
            "command_uuid": uuid,
            "state": state,
            "session_id": session_id,
        }),
    );
}

/// Writes a successful control response with this inner response.
fn control_success(out: &mut impl Write, request_id: &str, response: Value) {
    write_line(
        out,
        &json!({
            "type": "control_response",
            "response": {
                "subtype": "success",
                "request_id": request_id,
                "response": response,
            },
        }),
    );
}

/// Writes an interrupt's answer.
fn answer_interrupt(out: &mut impl Write, request_id: &str) {
    control_success(out, request_id, json!({"still_queued": []}));
}

/// Writes a successful result line with the AI's last words.
fn result_success(out: &mut impl Write, uuid: &str, session_id: &str, words: &str) {
    write_line(
        out,
        &json!({
            "type": "result",
            "subtype": "success",
            "is_error": false,
            "terminal_reason": "completed",
            "result": words,
            "user_message_uuid": uuid,
            "api_error_status": null,
            "session_id": session_id,
        }),
    );
}

/// Writes a failed result line with the AI's words.
fn result_error(
    out: &mut impl Write,
    uuid: &str,
    session_id: &str,
    subtype: &str,
    terminal_reason: &str,
    status: Option<u16>,
    words: &str,
) {
    write_line(
        out,
        &json!({
            "type": "result",
            "subtype": subtype,
            "is_error": true,
            "terminal_reason": terminal_reason,
            "result": words,
            "user_message_uuid": uuid,
            "api_error_status": status,
            "session_id": session_id,
        }),
    );
}

/// The stand-in Claude Code program.
fn stand_in_main() -> ExitCode {
    let args: Vec<String> = args_os()
        .skip(1)
        .map(|argument| argument.to_string_lossy().into_owned())
        .collect();
    let briefing = flag_value(&args, "--system-prompt").unwrap_or_default();
    let resume = flag_value(&args, "--resume");
    let not_signed_in = briefing.contains("stand-in: not-signed-in");
    let tools_unreachable = briefing.contains("stand-in: tools-unreachable");
    let slow_start = briefing.contains("stand-in: slow-start");
    let silent = resume.as_deref() == Some("silent-session");

    // A conversation that does not exist: one result line, no answer to initialize, code 1.
    if resume.as_deref() == Some("gone-session") {
        let stdout = std::io::stdout();
        let mut out = stdout.lock();
        write_line(
            &mut out,
            &json!({
                "type": "result",
                "subtype": "error_during_execution",
                "is_error": true,
                "result": "",
            }),
        );
        return ExitCode::FAILURE;
    }

    let session_id = match resume.as_deref() {
        Some(name) if name != "silent-session" => name.to_string(),
        _ => format!("stand-in-session-{}", std::process::id()),
    };
    let stdout = std::io::stdout();
    let mut out = stdout.lock();
    let stdin = std::io::stdin();
    let mut input = BufReader::new(stdin.lock());
    let mut initialize_count = 0usize;
    let mut mcp_requests: Vec<Value> = Vec::new();

    'read: while let Some(value) = read_line(&mut input) {
        let kind = value
            .get("type")
            .and_then(Value::as_str)
            .unwrap_or_default();
        if kind == "control_request" {
            let request_id = value
                .get("request_id")
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_string();
            let subtype = value
                .pointer("/request/subtype")
                .and_then(Value::as_str)
                .unwrap_or_default();
            match subtype {
                "initialize" => {
                    if slow_start {
                        let _ = std::fs::write(SLOW_START_BEGAN, std::process::id().to_string());
                        std::thread::sleep(SLOW_START);
                    }
                    initialize_count += 1;
                    let account = if not_signed_in {
                        json!({"tokenSource": "none"})
                    } else {
                        json!({
                            "tokenSource": "oauth",
                            "email": "person@example.com",
                            "organization": "Example",
                        })
                    };
                    control_success(&mut out, &request_id, json!({"account": account}));
                }
                "mcp_set_servers" => {
                    if let Some(request) = value.get("request") {
                        mcp_requests.push(request.clone());
                    }
                    let response = if tools_unreachable {
                        json!({
                            "added": ["blank"],
                            "removed": [],
                            "errors": {"blank": "ECONNREFUSED: Unable to connect."},
                        })
                    } else {
                        json!({"added": ["blank"], "removed": [], "errors": {}})
                    };
                    control_success(&mut out, &request_id, response);
                }
                "interrupt" => answer_interrupt(&mut out, &request_id),
                _ => write_line(
                    &mut out,
                    &json!({
                        "type": "control_response",
                        "response": {
                            "subtype": "error",
                            "request_id": request_id,
                            "error": "unknown request",
                            "error_code": "unknown_request",
                        },
                    }),
                ),
            }
            continue;
        }
        if kind != "user" {
            continue;
        }
        if slow_start {
            let _ = std::fs::write(SLOW_START_REQUEST, std::process::id().to_string());
        }
        let uuid = value
            .get("uuid")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_string();
        let content = value
            .pointer("/message/content")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_string();
        if silent {
            continue;
        }
        lifecycle(&mut out, &uuid, "queued", &session_id);
        lifecycle(&mut out, &uuid, "started", &session_id);
        write_line(
            &mut out,
            &json!({
                "type": "system",
                "subtype": "init",
                "session_id": session_id,
                "user_message_uuids": [uuid],
            }),
        );
        if content.contains("stand-in: wait") {
            let mut interrupted = false;
            while let Some(inner) = read_line(&mut input) {
                if inner.get("type").and_then(Value::as_str) == Some("control_request")
                    && inner.pointer("/request/subtype").and_then(Value::as_str)
                        == Some("interrupt")
                {
                    let request_id = inner
                        .get("request_id")
                        .and_then(Value::as_str)
                        .unwrap_or_default();
                    answer_interrupt(&mut out, request_id);
                    interrupted = true;
                    break;
                }
            }
            if !interrupted {
                break 'read;
            }
            result_error(
                &mut out,
                &uuid,
                &session_id,
                "error_during_execution",
                "aborted_tools",
                None,
                "",
            );
            lifecycle(&mut out, &uuid, "completed", &session_id);
            continue;
        }
        if content.contains("stand-in: die") {
            let _ = out.flush();
            std::process::exit(0);
        }
        if content.contains("stand-in: exit-after") {
            result_success(&mut out, &uuid, &session_id, "Goodbye.");
            lifecycle(&mut out, &uuid, "completed", &session_id);
            let _ = out.flush();
            std::process::exit(0);
        }
        if content.contains("stand-in: tool") {
            write_line(
                &mut out,
                &json!({
                    "type": "assistant",
                    "message": {"content": [{
                        "type": "tool_use",
                        "id": "tool-1",
                        "name": "mcp__blank__read",
                        "input": {},
                    }]},
                    "user_message_uuid": uuid,
                }),
            );
            write_line(
                &mut out,
                &json!({
                    "type": "user",
                    "message": {"content": [{
                        "type": "tool_result",
                        "tool_use_id": "tool-1",
                        "content": "ok",
                    }]},
                }),
            );
            result_success(&mut out, &uuid, &session_id, "Tool finished.");
            lifecycle(&mut out, &uuid, "completed", &session_id);
            continue;
        }
        if content.contains("stand-in: other-result") {
            write_line(
                &mut out,
                &json!({
                    "type": "result",
                    "subtype": "success",
                    "is_error": false,
                    "terminal_reason": "completed",
                    "result": "Not this one.",
                    "user_message_uuid": "some-other-uuid",
                    "session_id": session_id,
                }),
            );
            write_line(
                &mut out,
                &json!({
                    "type": "result",
                    "subtype": "success",
                    "is_error": false,
                    "terminal_reason": "completed",
                    "result": "Still not this one.",
                    "session_id": session_id,
                }),
            );
            result_success(&mut out, &uuid, &session_id, "Right one.");
            lifecycle(&mut out, &uuid, "completed", &session_id);
            continue;
        }
        if content.contains("stand-in: auth-fail") {
            write_line(
                &mut out,
                &json!({
                    "type": "assistant",
                    "message": {"content": [{"type": "text", "text": "Not logged in"}]},
                    "user_message_uuid": uuid,
                    "error": "authentication_failed",
                }),
            );
            result_error(
                &mut out,
                &uuid,
                &session_id,
                "success",
                "api_error",
                None,
                "Not logged in · Please run /login",
            );
            lifecycle(&mut out, &uuid, "completed", &session_id);
            continue;
        }
        if content.contains("stand-in: rate-limit") {
            write_line(
                &mut out,
                &json!({
                    "type": "assistant",
                    "message": {"content": [{"type": "text", "text": "Limit reached"}]},
                    "user_message_uuid": uuid,
                    "error": "rate_limit",
                }),
            );
            result_error(
                &mut out,
                &uuid,
                &session_id,
                "error_during_execution",
                "api_error",
                Some(429),
                "You've hit your limit · resets 3pm (UTC)",
            );
            lifecycle(&mut out, &uuid, "completed", &session_id);
            continue;
        }
        if content.contains("stand-in: agent-fail-empty") {
            result_error(
                &mut out,
                &uuid,
                &session_id,
                "error_during_execution",
                "completed",
                None,
                "",
            );
            lifecycle(&mut out, &uuid, "completed", &session_id);
            continue;
        }
        if content.contains("stand-in: agent-fail") {
            result_error(
                &mut out,
                &uuid,
                &session_id,
                "error_during_execution",
                "completed",
                None,
                "Something broke.",
            );
            lifecycle(&mut out, &uuid, "completed", &session_id);
            continue;
        }
        if content.contains("stand-in: report") {
            let mut env = serde_json::Map::new();
            for (name, value) in std::env::vars_os() {
                env.insert(
                    name.to_string_lossy().into_owned(),
                    Value::String(value.to_string_lossy().into_owned()),
                );
            }
            let cwd = std::env::current_dir()
                .map(|folder| folder.to_string_lossy().into_owned())
                .unwrap_or_default();
            let report = json!({
                "args": &args,
                "cwd": cwd,
                "env": Value::Object(env),
                "pid": std::process::id(),
                "session_id": &session_id,
                "resume": &resume,
                "mcp": &mcp_requests,
                "initialize_count": initialize_count,
                "prompt": &content,
            });
            result_success(&mut out, &uuid, &session_id, &report.to_string());
            lifecycle(&mut out, &uuid, "completed", &session_id);
            continue;
        }
        let words = content
            .find("stand-in: say ")
            .map(|at| content[at + "stand-in: say ".len()..].trim().to_string())
            .unwrap_or_else(|| content.clone());
        result_success(&mut out, &uuid, &session_id, &words);
        lifecycle(&mut out, &uuid, "completed", &session_id);
    }
    ExitCode::SUCCESS
}
