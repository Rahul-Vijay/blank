//! Starts the Blank server with a stand-in for an AI on a throwaway workspace, has the
//! stand-in use Blank's tools and checks what they say and who may reach them.

use std::{
    io::{Read, Write},
    net::TcpStream,
    path::{Path, PathBuf},
    process::ExitCode,
    time::{Duration, SystemTime, UNIX_EPOCH},
};

use anyhow::Context;
use blank_client::{Connection, LocalServer, Notices, Setup};
use blank_core::{ItemState, QuotePiece, TodayItem, Turn, TurnFailure, TurnState};
use blank_protocol::{Ask, Decision, Nothing, Notice, Status, WorkspacePhase, call};
use serde_json::{Value, json};

/// How long the workspace may take to open. The first run on a computer downloads Postgres.
const OPEN_WAIT: Duration = Duration::from_secs(180);

/// How long a turn may take to get where a check waits for it.
const TURN_WAIT: Duration = Duration::from_secs(30);

/// How long the tools' door may take to answer a knock.
const KNOCK_WAIT: Duration = Duration::from_secs(10);

/// A table of pets and the list that shows it, as an AI would write them.
const PETS_UP: &str = r#"CREATE TABLE org.pets (
    id bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    name text NOT NULL,
    owner text);
CREATE VIEW org.pet_list AS
SELECT p.name AS "Pet", p.owner AS "Owner", p.id AS pet_id
  FROM org.pets p
 ORDER BY p.name;
COMMENT ON VIEW org.pet_list IS '{"list": {"name": "Pets", "order": 1}}';"#;

/// What undoes it.
const PETS_DOWN: &str = "DROP VIEW org.pet_list;\nDROP TABLE org.pets;";

/// A rule for pets that arrive, as an AI would write it.
const RULE_UP: &str = r#"CREATE FUNCTION org.on_pet_arrived(fact jsonb) RETURNS SETOF jsonb
LANGUAGE sql STABLE AS $f$
    SELECT jsonb_build_object(
        'card', jsonb_build_object(
            'name', fact->>'name',
            'meta', 'Pet arrived',
            'plan', 'Add ' || (fact->>'name') || ' to the pets.',
            'done', (fact->>'name') || ' added.'),
        'changes', jsonb_build_array(jsonb_build_object(
            'op', 'insert',
            'table', 'pets',
            'row', jsonb_build_object('name', fact->>'name', 'owner', fact->>'owner'))))
$f$;
COMMENT ON FUNCTION org.on_pet_arrived(jsonb) IS
    'Reads name: the pet. owner: who it belongs to.';"#;

/// What undoes it.
const RULE_DOWN: &str = "DROP FUNCTION org.on_pet_arrived(jsonb);";

/// A change that adds the breed of a pet and shows it in the pets list.
const BREED_UP: &str = r#"ALTER TABLE org.pets ADD COLUMN breed text;
DROP VIEW org.pet_list;
CREATE VIEW org.pet_list AS
SELECT p.name AS "Pet", p.owner AS "Owner", p.breed AS "Breed", p.id AS pet_id
  FROM org.pets p
 ORDER BY p.name;
COMMENT ON VIEW org.pet_list IS '{"list": {"name": "Pets", "order": 1}}';"#;

/// What undoes it.
const BREED_DOWN: &str = r#"DROP VIEW org.pet_list;
CREATE VIEW org.pet_list AS
SELECT p.name AS "Pet", p.owner AS "Owner", p.id AS pet_id
  FROM org.pets p
 ORDER BY p.name;
COMMENT ON VIEW org.pet_list IS '{"list": {"name": "Pets", "order": 1}}';
ALTER TABLE org.pets DROP COLUMN breed;"#;

/// A change that adds the colour of a pet.
const COLOUR_UP: &str = "ALTER TABLE org.pets ADD COLUMN colour text;";

/// What undoes it.
const COLOUR_DOWN: &str = "ALTER TABLE org.pets DROP COLUMN colour;";

/// A change that adds notes for a pet.
const NOTES_UP: &str = "ALTER TABLE org.pets ADD COLUMN notes text;";

/// What undoes it.
const NOTES_DOWN: &str = "ALTER TABLE org.pets DROP COLUMN notes;";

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
    // The check starts this same program again as the server.
    if let Some(ended) = blank_server::run_if_asked() {
        return ended;
    }

    let state_dir = throwaway_state_dir();
    let mut checks = Checks::default();
    if let Err(error) = run(&state_dir, &mut checks) {
        println!("FAIL tools: {error:#}");
        checks.failed = true;
    }
    if state_dir.exists() {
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

fn run(state_dir: &Path, checks: &mut Checks) -> anyhow::Result<()> {
    let program = std::env::current_exe().context("find this program")?;
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_time()
        .build()
        .context("start a runtime to wait on")?;

    let mut server = LocalServer::start(&program, setup(state_dir))?;
    let (link, mut notices) = server.connect()?;
    let used = runtime.block_on(use_tools(&link, &mut notices, checks));
    // Whoever is not a session with an AI is turned away at the tools' door.
    let knocked = knock_as_others(server.port(), server.secret(), checks);
    drop(link);
    checks.record("the server stops when the app leaves", server.stop());
    checks.record(
        "the database stopped with it",
        !state_dir.join("data").join("postmaster.pid").exists(),
    );
    used.and(knocked)
}

/// Has the stand-in use Blank's tools, one request for each use.
async fn use_tools(
    link: &Connection,
    notices: &mut Notices,
    checks: &mut Checks,
) -> anyhow::Result<()> {
    let status = tokio::time::timeout(OPEN_WAIT, opened(link, notices))
        .await
        .context("the workspace did not open in time")??;
    checks.record(
        "the workspace opens",
        status.workspace == WorkspacePhase::Open,
    );
    // Whatever the server said so far is not about a turn.
    while notices.try_recv().is_ok() {}

    let listed = ask(link, notices, "tools-0001-list", "stand-in: tools", None).await?;
    println!("the tools: {}", words(&listed));
    checks.record(
        "the AI is told which tools there are",
        listed.state == TurnState::Completed
            && words(&listed)
                == "guide, workspace, read, today, withdraw, try_change, propose_change, \
                    propose_rows, fact",
    );

    // The map of a workspace that holds nothing yet, asked for in the same conversation:
    // the session is the one that was kept, and so is its pass.
    let asked = link
        .call::<call::Say>(request(
            "tools-0002-map",
            "stand-in: tool workspace",
            Some(listed.thread),
        ))
        .await?;
    let told = follow(notices, asked.turn, is_over).await?;
    let steps: Vec<String> = told.iter().map(step).collect();
    println!("a turn that uses a tool: {}", steps.join(", "));
    checks.record(
        "the app is told which tool a turn uses",
        steps == ["queued", "running", "running workspace", "completed"],
    );
    let map = told.last().map(words).unwrap_or_default();
    checks.record(
        "the AI reads the workspace's map",
        map.starts_with("Tables\n\n(none)\n")
            && map.contains("\nLists, in the order the top bar shows them\n\n(none)\n"),
    );

    let absent = ask(
        link,
        notices,
        "tools-0003-absent",
        r#"stand-in: tool workspace {"show": "org.nothing_here"}"#,
        None,
    )
    .await?;
    checks.record(
        "a thing the workspace does not have is said to be absent",
        absent.state == TurnState::Completed
            && words(&absent) == "The workspace has nothing named nothing_here.",
    );

    let wrong = ask(
        link,
        notices,
        "tools-0004-wrong",
        r#"stand-in: tool workspace {"sho": "jobs"}"#,
        None,
    )
    .await?;
    checks.record(
        "a tool says no to what it does not take",
        wrong.state == TurnState::Completed
            && words(&wrong).starts_with("The tool said no: The arguments are not right: "),
    );

    let unknown = ask(
        link,
        notices,
        "tools-0005-unknown",
        "stand-in: tool no_such_tool",
        None,
    )
    .await?;
    checks.record(
        "a tool Blank does not have is refused",
        unknown.state == TurnState::Failed
            && unknown.failure == Some(TurnFailure::Agent)
            && unknown.error.as_deref()
                == Some("The tools refused: Blank has no tool named no_such_tool."),
    );
    use_guide(link, notices, checks).await?;
    use_read(link, notices, checks).await?;
    use_try_change(link, notices, checks).await?;
    use_propose_change(link, notices, checks).await?;
    use_propose_rows(link, notices, checks).await?;
    use_withdraw(link, notices, checks).await?;
    use_fact(link, notices, checks).await?;
    use_change_with_rows(link, notices, checks).await?;
    use_tried_change(link, notices, checks).await
}

/// Has the stand-in read the manual.
async fn use_guide(
    link: &Connection,
    notices: &mut Notices,
    checks: &mut Checks,
) -> anyhow::Result<()> {
    let begins = tool(link, notices, "tools-guide-begins", "guide", json!({})).await?;
    checks.record(
        "the AI reads where the manual begins",
        begins.starts_with("# Working in a Blank workspace\n"),
    );
    let asked = json!({"about": "Cards"});
    let topic = tool(link, notices, "tools-guide-topic", "guide", asked).await?;
    checks.record(
        "the AI reads one topic of the manual",
        topic.starts_with("# Cards\n"),
    );
    let editing = tool(
        link,
        notices,
        "tools-guide-editing",
        "guide",
        json!({"about": "editing"}),
    )
    .await?;
    checks.record(
        "the guide has the topic on changing things by hand",
        editing.starts_with("# What a person changes by hand\n"),
    );
    let pages = tool(
        link,
        notices,
        "tools-guide-pages",
        "guide",
        json!({"about": "pages"}),
    )
    .await?;
    checks.record(
        "the guide has the topic on pages and blocks",
        pages.starts_with("# Pages and blocks\n"),
    );
    let actions = tool(
        link,
        notices,
        "tools-guide-actions",
        "guide",
        json!({"about": "actions"}),
    )
    .await?;
    checks.record(
        "the guide has the topic on actions",
        actions.starts_with("# Actions\n"),
    );
    let people = tool(
        link,
        notices,
        "tools-guide-people",
        "guide",
        json!({"about": "people"}),
    )
    .await?;
    checks.record(
        "the guide has the topic on people and who sees what",
        people.starts_with("# People and who sees what\n"),
    );
    let asked = json!({"about": "prices"});
    let absent = tool(link, notices, "tools-guide-absent", "guide", asked).await?;
    checks.record(
        "a topic the manual does not have is refused",
        absent
            == "The tool said no: The guide has no topic named prices. Its topics are lists, \
                sheets, facts, changes, rows, cards, editing, pages, actions, people.",
    );
    Ok(())
}

/// Has the stand-in read rows.
async fn use_read(
    link: &Connection,
    notices: &mut Notices,
    checks: &mut Checks,
) -> anyhow::Result<()> {
    let asked = json!({
        "sql": "SELECT n, n * 2 AS twice FROM generate_series(1, 5) AS n ORDER BY n",
        "limit": 2,
    });
    let rows = tool(link, notices, "tools-read-rows", "read", asked).await?;
    checks.record(
        "the AI reads rows, and is told when there are more",
        rows == "{\"n\":1,\"twice\":2}\n{\"n\":2,\"twice\":4}\n\
                 (There are more rows. These are the first 2.)",
    );
    let asked = json!({"sql": "SELECT 1 AS one WHERE false"});
    let none = tool(link, notices, "tools-read-none", "read", asked).await?;
    checks.record("a read that finds nothing says so", none == "(no rows)");

    let asked = json!({"sql": "SELECT blank.run('CREATE TABLE org.sneaky (id integer)')"});
    let refused = tool(link, notices, "tools-read-write", "read", asked).await?;
    let asked = json!({"show": "sneaky"});
    let made = tool(link, notices, "tools-read-made", "workspace", asked).await?;
    checks.record(
        "a read cannot change the workspace",
        refused.starts_with("The tool said no: The query was refused: ")
            && made == "The workspace has nothing named sneaky.",
    );

    // A query that takes more than a second is answered like any other. The database
    // library would log such a statement with its text, if commit 0 had not turned that off.
    let asked = json!({"sql": "SELECT 1 AS waited FROM pg_sleep(1.2)"});
    let slow = tool(link, notices, "tools-read-slow", "read", asked).await?;
    checks.record("a read may take its time", slow == "{\"waited\":1}");

    let asked = json!({"sql": "SELECT session_user AS login"});
    let who = tool(link, notices, "tools-read-who", "read", asked).await?;
    let login = serde_json::from_str::<Value>(&who)
        .ok()
        .and_then(|row| row.get("login").and_then(Value::as_str).map(str::to_string));
    let read_as = match &login {
        Some(login) => {
            let asked = json!({"sql": "SELECT current_user", "as": login});
            tool(link, notices, "tools-read-as", "read", asked).await?
        }
        None => String::new(),
    };
    checks.record(
        "a read can run as the session's own login",
        login
            .as_ref()
            .is_some_and(|login| read_as == format!("{{\"current_user\":\"{login}\"}}")),
    );
    let asked = json!({"sql": "SELECT 1 AS one", "as": "nobody_here"});
    let nobody = tool(link, notices, "tools-read-as-nobody", "read", asked).await?;
    checks.record(
        "a read as a login that is not there is refused",
        nobody.starts_with("The tool said no: The query was refused: ")
            && nobody.contains("nobody_here"),
    );
    Ok(())
}

/// Has the stand-in try changes to the structure. None of them is kept.
async fn use_try_change(
    link: &Connection,
    notices: &mut Notices,
    checks: &mut Checks,
) -> anyhow::Result<()> {
    let asked = json!({"up": PETS_UP, "down": PETS_DOWN});
    let works = tool(link, notices, "tools-try-works", "try_change", asked).await?;
    checks.record(
        "a change is tried, and the AI is told what it would do",
        works.starts_with("The change works, and its undo puts everything back.\nIt would:\n- ")
            && works.contains("\n- add table pets")
            && works.contains("\n- add column pets.owner")
            && works.contains("\n- add view pet_list"),
    );
    let asked = json!({"up": PETS_UP, "down": "DROP VIEW org.pet_list;"});
    let left = tool(link, notices, "tools-try-left", "try_change", asked).await?;
    checks.record(
        "a change whose undo leaves something behind is refused",
        left.starts_with("The tool said no: Undoing this change would not put everything back: ")
            && left.contains("table pets"),
    );
    let asked = json!({
        "up": "CREATE TABLE org.pets (id bigint PRIMARY KEY); SELEC 1;",
        "down": "DROP TABLE org.pets;",
    });
    let broken = tool(link, notices, "tools-try-broken", "try_change", asked).await?;
    checks.record(
        "a change that cannot run is refused",
        broken.starts_with("The tool said no: The change could not run: "),
    );
    let asked = json!({"show": "pets"});
    let kept = tool(link, notices, "tools-try-kept", "workspace", asked).await?;
    checks.record(
        "a trial keeps nothing",
        kept == "The workspace has nothing named pets.",
    );

    let who = tool(
        link,
        notices,
        "tools-try-who",
        "read",
        json!({"sql": "SELECT session_user AS login"}),
    )
    .await?;
    let login = serde_json::from_str::<Value>(&who)
        .ok()
        .and_then(|row| row.get("login").and_then(Value::as_str).map(str::to_string));
    let with_checks = match &login {
        Some(login) => {
            let asked = json!({
                "up": "CREATE TABLE org.trial_bench (id integer);",
                "down": "DROP TABLE org.trial_bench;",
                "checks": [{"as": login, "sql": "SELECT count(*) AS n FROM org.trial_bench"}],
            });
            tool(link, notices, "tools-try-checks", "try_change", asked).await?
        }
        None => String::new(),
    };
    let block = login.as_ref().map(|login| {
        format!(
            "Checks, each run as its person after the change and then thrown away:\nAs {login}:\n{{\"n\":0}}\n"
        )
    });
    checks.record(
        "a trial with checks says what each person saw before the number it was given",
        block.as_ref().is_some_and(|block| {
            tried_number(&with_checks).is_some_and(|number| {
                with_checks.starts_with(
                    "The change works, and its undo puts everything back.\nIt would:\n- ",
                ) && with_checks.ends_with(&format!("{block}{}", tried_line(number)))
            })
        }),
    );

    let refused_checks = tool(
        link,
        notices,
        "tools-try-propose-checks",
        "propose_change",
        json!({
            "title": "Add a bench",
            "up": "CREATE TABLE org.trial_bench (id integer);",
            "down": "DROP TABLE org.trial_bench;",
            "checks": [{"as": "priya", "sql": "SELECT 1 AS one"}],
            "card": {"name": "Bench", "plan": "Add a bench."},
        }),
    )
    .await?;
    checks.record(
        "propose_change refuses checks",
        refused_checks.starts_with("The tool said no: The arguments are not right: ")
            && refused_checks.contains("checks"),
    );
    Ok(())
}

/// Has the stand-in put a change to the structure on Today, and approves it as the app
/// does.
async fn use_propose_change(
    link: &Connection,
    notices: &mut Notices,
    checks: &mut Checks,
) -> anyhow::Result<()> {
    let asked = json!({
        "title": "Add a list of pets",
        "up": PETS_UP,
        "down": PETS_DOWN,
        "card": {
            "name": "Pets list",
            "meta": "You asked",
            "plan": "Add a list of pets with their owners.",
            "done": "Pets list added.",
        },
    });
    let said = tool(link, notices, "tools-change-waits", "propose_change", asked).await?;
    let rows = today(link).await?;
    let waits = rows.iter().find(|row| row.name == "Pets list");
    checks.record(
        "a change the AI prepares waits on Today",
        said == "The change now waits on Today for a person's yes. Nothing changes until then."
            && rows.len() == 1
            && waits.is_some_and(|row| {
                row.state == ItemState::Waiting
                    && row.plan == "Add a list of pets with their owners."
            }),
    );
    let approved = match waits {
        Some(row) => approve(link, row.id).await?,
        None => false,
    };
    let map = tool(link, notices, "tools-change-map", "workspace", json!({})).await?;
    checks.record(
        "approving it changes the workspace",
        approved
            && map.contains("org.pets, 0 rows")
            && map.contains("Pets: org.pet_list, a view, 0 rows"),
    );

    // The card is looked at before the change is tried.
    let asked = json!({
        "title": "Add a list of pets again",
        "up": PETS_UP,
        "down": PETS_DOWN,
        "card": {"name": "Pets list"},
    });
    let said = tool(link, notices, "tools-change-card", "propose_change", asked).await?;
    checks.record(
        "a card that does not say what approving does is refused",
        said == "The tool said no: The card needs \"plan\" as text. The guide on cards says \
                 what goes in it.",
    );
    let asked = json!({
        "title": "Add the day a pet was born",
        "up": "ALTER TABLE org.pets ADD COLUMN born_on date;",
        "down": "SELECT 1;",
        "card": {"name": "Pets", "plan": "Add the day a pet was born."},
    });
    let said = tool(link, notices, "tools-change-undo", "propose_change", asked).await?;
    checks.record(
        "a change that cannot be undone is not put on Today",
        said.starts_with(
            "The tool said no: Nothing was prepared. Undoing this change would not put \
             everything back: ",
        ) && today(link).await?.len() == 1,
    );
    Ok(())
}

/// Has the stand-in put row changes on Today, and approves them as the app does.
async fn use_propose_rows(
    link: &Connection,
    notices: &mut Notices,
    checks: &mut Checks,
) -> anyhow::Result<()> {
    let asked = json!({
        "card": {
            "name": "Biscuit",
            "meta": "You asked",
            "plan": "Add Biscuit, who belongs to Dana.",
            "done": "Biscuit added.",
        },
        "changes": [
            {"op": "insert", "table": "pets", "row": {"name": "Biscuit", "owner": "Dana"}},
        ],
    });
    let said = tool(link, notices, "tools-rows-wait", "propose_rows", asked).await?;
    let rows = today(link).await?;
    let waits = rows.iter().find(|row| row.name == "Biscuit");
    checks.record(
        "row changes the AI prepares wait on Today",
        said == "The row changes now wait on Today for a person's yes. Nothing changes until \
                 then."
            && rows.len() == 2
            && waits.is_some_and(|row| row.state == ItemState::Waiting),
    );
    let approved = match waits {
        Some(row) => approve(link, row.id).await?,
        None => false,
    };
    let asked = json!({"sql": "SELECT \"Pet\", \"Owner\" FROM org.pet_list"});
    let read = tool(link, notices, "tools-rows-read", "read", asked).await?;
    checks.record(
        "approving them changes the rows",
        approved && read == r#"{"Pet":"Biscuit","Owner":"Dana"}"#,
    );

    let asked = json!({
        "card": {"name": "Rex", "plan": "Add Rex."},
        "changes": [{"op": "insert", "table": "pets", "row": {"nope": 1}}],
    });
    let said = tool(link, notices, "tools-rows-wrong", "propose_rows", asked).await?;
    checks.record(
        "row changes that would not work are refused",
        said.starts_with(
            "The tool said no: These row changes would not work, so nothing was prepared: ",
        ),
    );
    let asked = json!({
        "card": {"name": "Rex", "plan": "Add Rex."},
        "changes": [
            {"op": "insert", "table": "pets", "row": {"id": 99, "name": "Rex"}, "exact": true},
        ],
    });
    let said = tool(link, notices, "tools-rows-exact", "propose_rows", asked).await?;
    checks.record(
        "a row change cannot set what a table fills by itself",
        said == "The tool said no: Row change 1 has \"exact\", which a row change cannot \
                 have. It can have op, table, row, key, set, as, expect."
            && today(link).await?.len() == 2,
    );
    Ok(())
}

/// Has the stand-in read Today, withdraw a waiting row, and see it gone.
async fn use_withdraw(
    link: &Connection,
    notices: &mut Notices,
    checks: &mut Checks,
) -> anyhow::Result<()> {
    let asked = json!({
        "card": {
            "name": "Rex",
            "plan": "Add Rex.",
        },
        "changes": [
            {"op": "insert", "table": "pets", "row": {"name": "Rex", "owner": "Sam"}},
        ],
    });
    let said = tool(link, notices, "tools-withdraw-waits", "propose_rows", asked).await?;
    let rows = today(link).await?;
    let row = rows
        .iter()
        .find(|row| row.name == "Rex" && row.state == ItemState::Waiting)
        .map(|row| row.id)
        .unwrap_or(0);
    let seen = tool(link, notices, "tools-withdraw-today", "today", json!({})).await?;
    println!("the today tool: {seen}");
    checks.record(
        "the AI reads Today and sees the row it just prepared",
        said == "The row changes now wait on Today for a person's yes. Nothing changes until then."
            && row != 0
            && seen.contains(&format!("#{row} waiting: Rex — Add Rex.")),
    );
    let withdrew = tool(
        link,
        notices,
        "tools-withdraw-do",
        "withdraw",
        json!({"row": row}),
    )
    .await?;
    let after = tool(link, notices, "tools-withdraw-gone", "today", json!({})).await?;
    let app_after = today(link).await?;
    checks.record(
        "a row the AI withdraws leaves Today for the AI and for the app",
        withdrew == format!("Row {row} is off Today for good. It cannot be approved or undone.")
            && !after.contains(&format!("#{row} "))
            && app_after.iter().all(|item| item.id != row)
            && app_after.len() == 2,
    );
    let approved = app_after
        .iter()
        .find(|item| item.state == ItemState::Approved)
        .map(|item| item.id);
    let refused = match approved {
        Some(id) => {
            tool(
                link,
                notices,
                "tools-withdraw-approved",
                "withdraw",
                json!({"row": id}),
            )
            .await?
        }
        None => String::new(),
    };
    checks.record(
        "an approved row cannot be withdrawn by the AI",
        approved.is_some_and(|id| {
            refused
                == format!(
                    "The tool said no: Row {id} is approved. The person undoes approved rows themselves."
                )
        }),
    );
    Ok(())
}

/// Has the stand-in record a fact: before the workspace has a rule for its kind, and
/// after.
async fn use_fact(
    link: &Connection,
    notices: &mut Notices,
    checks: &mut Checks,
) -> anyhow::Result<()> {
    let arrived = json!({
        "kind": "pet_arrived",
        "data": {"name": "Miso", "owner": "Lee"},
        "source": "You typed",
        "quote": "Miso arrived, she is with Lee",
    });
    let said = tool(link, notices, "tools-fact-no-rule", "fact", arrived.clone()).await?;
    checks.record(
        "a fact of a kind without a rule is refused",
        said == "The tool said no: The workspace has no rule for facts of kind pet_arrived, \
                 so nothing was prepared. The map lists the kinds it handles. Without a rule, \
                 prepare the rows with propose_rows."
            && today(link).await?.len() == 2,
    );

    // The rule arrives the way everything does: as a change a person approves.
    let asked = json!({
        "title": "Add a rule for pets that arrive",
        "up": RULE_UP,
        "down": RULE_DOWN,
        "card": {
            "name": "Rule for pets that arrive",
            "plan": "Prepare a new pet whenever one arrives.",
        },
    });
    tool(link, notices, "tools-fact-rule", "propose_change", asked).await?;
    let rows = today(link).await?;
    let rule = rows
        .iter()
        .find(|row| row.name == "Rule for pets that arrive");
    let ruled = match rule {
        Some(row) => approve(link, row.id).await?,
        None => false,
    };

    let said = tool(link, notices, "tools-fact-rule-acts", "fact", arrived).await?;
    let rows = today(link).await?;
    let waits = rows.iter().find(|row| row.name == "Miso");
    checks.record(
        "a fact has the workspace's rule prepare a row on Today",
        ruled
            && said == "The fact is recorded, and the workspace's rule prepared 1 row on Today."
            && waits.is_some_and(|row| {
                row.state == ItemState::Waiting && row.plan == "Add Miso to the pets."
            }),
    );
    let quoted = QuotePiece {
        text: "Miso arrived, she is with Lee".to_string(),
        marked: false,
    };
    let proof = waits.and_then(|row| row.proof.as_ref());
    checks.record(
        "the row says where the fact came from",
        proof.is_some_and(|proof| proof.source == "You typed" && proof.quote == [quoted]),
    );
    let approved = match waits {
        Some(row) => approve(link, row.id).await?,
        None => false,
    };
    let asked = json!({"sql": "SELECT name, owner FROM org.pets ORDER BY id"});
    let read = tool(link, notices, "tools-fact-read", "read", asked).await?;
    checks.record(
        "approving it adds what the rule wrote",
        approved
            && read
                == "{\"name\":\"Biscuit\",\"owner\":\"Dana\"}\n{\"name\":\"Miso\",\"owner\":\"Lee\"}",
    );
    Ok(())
}

/// Has the stand-in propose a new column together with the values that fill it in one
/// call, approves it once as the app does, and reads the list.
async fn use_change_with_rows(
    link: &Connection,
    notices: &mut Notices,
    checks: &mut Checks,
) -> anyhow::Result<()> {
    let rows = json!([
        {"op": "update", "table": "pets", "key": {"id": 1}, "set": {"breed": "Corgi"}},
        {"op": "update", "table": "pets", "key": {"id": 2}, "set": {"breed": "Shorthair"}},
    ]);
    let trial = tool(
        link,
        notices,
        "tools-rows-try",
        "try_change",
        json!({
            "up": BREED_UP,
            "down": BREED_DOWN,
            "rows": rows.clone(),
        }),
    )
    .await?;
    let unlisted = tool(
        link,
        notices,
        "tools-rows-try-map",
        "workspace",
        json!({"show": "pets"}),
    )
    .await?;
    checks.record(
        "a change with its rows is tried and keeps nothing",
        trial.starts_with("The change works, and its undo puts everything back.\nIt would:\n- ")
            && trial.contains("\n- add column pets.breed")
            && !unlisted.contains("breed"),
    );
    let today_before = today(link).await?.len();
    let asked = json!({
        "title": "Record the breed of each pet",
        "up": BREED_UP,
        "down": BREED_DOWN,
        "rows": rows,
        "card": {
            "name": "Pets",
            "meta": "You asked",
            "plan": "Add the breed of each pet and fill it in for Biscuit and Miso.",
            "done": "Pets show their breed.",
        },
    });
    let said = tool(link, notices, "tools-rows-change", "propose_change", asked).await?;
    let rows_now = today(link).await?;
    let waits = rows_now
        .iter()
        .find(|row| row.name == "Pets" && row.state == ItemState::Waiting);
    checks.record(
        "a change with its rows waits on Today as one row",
        said == "The change now waits on Today for a person's yes. Nothing changes until then."
            && rows_now.len() == today_before + 1
            && waits.is_some(),
    );
    let approved = match waits {
        Some(row) => approve(link, row.id).await?,
        None => false,
    };
    let read = tool(
        link,
        notices,
        "tools-rows-change-read",
        "read",
        json!({"sql": "SELECT \"Pet\", \"Breed\" FROM org.pet_list ORDER BY \"Pet\""}),
    )
    .await?;
    checks.record(
        "approving it once gives the column and the list shows the values",
        approved
            && read
                == "{\"Pet\":\"Biscuit\",\"Breed\":\"Corgi\"}\n{\"Pet\":\"Miso\",\"Breed\":\"Shorthair\"}",
    );
    Ok(())
}

/// Has the stand-in try a change, propose it by the number it was given, and approve it;
/// then the same with row changes that come with the change.
async fn use_tried_change(
    link: &Connection,
    notices: &mut Notices,
    checks: &mut Checks,
) -> anyhow::Result<()> {
    let trial = tool(
        link,
        notices,
        "tools-tried-try",
        "try_change",
        json!({"up": COLOUR_UP, "down": COLOUR_DOWN}),
    )
    .await?;
    let Some(number) = tried_number(&trial) else {
        checks.record(
            "a change that passes its trial answers with a number",
            false,
        );
        return Ok(());
    };
    checks.record(
        "a change that passes its trial answers with a number",
        trial.starts_with("The change works, and its undo puts everything back.\nIt would:\n- ")
            && trial.ends_with(&tried_line(number)),
    );
    let before = today(link).await?.len();
    let said = tool(
        link,
        notices,
        "tools-tried-waits",
        "propose_change",
        json!({
            "title": "Record each pet's colour",
            "tried": number,
            "card": {
                "name": "Pet colours",
                "meta": "You asked",
                "plan": "Add the colour of each pet.",
                "done": "Pets show their colour.",
            },
        }),
    )
    .await?;
    let rows = today(link).await?;
    let waits = rows
        .iter()
        .find(|row| row.name == "Pet colours" && row.state == ItemState::Waiting);
    checks.record(
        "a tried change is proposed by its number and waits on Today as one row",
        said == "The change now waits on Today for a person's yes. Nothing changes until then."
            && rows.len() == before + 1
            && waits.is_some(),
    );
    let approved = match waits {
        Some(row) => approve(link, row.id).await?,
        None => false,
    };
    let shown = tool(
        link,
        notices,
        "tools-tried-map",
        "workspace",
        json!({"show": "pets"}),
    )
    .await?;
    checks.record(
        "approving a tried change makes the change",
        approved && shown.contains("colour text"),
    );

    // A number Blank has already put on Today is not used a second time.
    let again = tool(
        link,
        notices,
        "tools-tried-again",
        "propose_change",
        json!({
            "title": "Record each pet's colour again",
            "tried": number,
            "card": {"name": "Pet colours", "plan": "Add the colour of each pet."},
        }),
    )
    .await?;
    checks.record(
        "a tried change cannot be proposed by its number twice",
        again
            == format!(
                "The tool said no: Nothing was prepared. Blank no longer has the change tried \
                 as {number}. Send up, down and rows again in propose_change."
            ),
    );
    let never = tool(
        link,
        notices,
        "tools-tried-never",
        "propose_change",
        json!({
            "title": "Record each pet's colour once more",
            "tried": 987_654,
            "card": {"name": "Pet colours", "plan": "Add the colour of each pet."},
        }),
    )
    .await?;
    checks.record(
        "a tried number Blank never gave is refused",
        never
            == "The tool said no: Nothing was prepared. Blank no longer has the change tried \
                as 987654. Send up, down and rows again in propose_change.",
    );
    let both = tool(
        link,
        notices,
        "tools-tried-both",
        "propose_change",
        json!({
            "title": "Record each pet's colour again",
            "tried": number,
            "up": COLOUR_UP,
            "down": COLOUR_DOWN,
            "card": {"name": "Pet colours", "plan": "Add the colour of each pet."},
        }),
    )
    .await?;
    checks.record(
        "a tried number and scripts together are refused",
        both == "The tool said no: Give tried or the scripts, not both.",
    );
    let neither = tool(
        link,
        notices,
        "tools-tried-neither",
        "propose_change",
        json!({
            "title": "Record each pet's colour again",
            "card": {"name": "Pet colours", "plan": "Add the colour of each pet."},
        }),
    )
    .await?;
    checks.record(
        "a proposal with neither a tried number nor scripts is refused",
        neither
            == "The tool said no: Give tried, the number try_change answered with, or the up \
                and down scripts.",
    );
    let broken = tool(
        link,
        notices,
        "tools-tried-fails",
        "try_change",
        json!({
            "up": "CREATE TABLE org.pets (id bigint PRIMARY KEY); SELEC 1;",
            "down": "DROP TABLE org.pets;",
        }),
    )
    .await?;
    checks.record(
        "a change that fails its trial answers with no number",
        broken.starts_with("The tool said no: The change could not run: ")
            && !broken.contains("Tried as"),
    );

    // The same with row changes that come with the change.
    let rows = json!([
        {"op": "update", "table": "pets", "key": {"id": 1}, "set": {"notes": "Likes walks"}},
        {"op": "update", "table": "pets", "key": {"id": 2}, "set": {"notes": "Quiet"}},
    ]);
    let trial = tool(
        link,
        notices,
        "tools-tried-rows-try",
        "try_change",
        json!({"up": NOTES_UP, "down": NOTES_DOWN, "rows": rows}),
    )
    .await?;
    let Some(number) = tried_number(&trial) else {
        checks.record(
            "a change with its rows that passes its trial answers with a number",
            false,
        );
        return Ok(());
    };
    checks.record(
        "a change with its rows that passes its trial answers with a number",
        trial.starts_with("The change works, and its undo puts everything back.\nIt would:\n- ")
            && trial.ends_with(&tried_line(number)),
    );
    let before = today(link).await?.len();
    let said = tool(
        link,
        notices,
        "tools-tried-rows-waits",
        "propose_change",
        json!({
            "title": "Record notes for each pet",
            "tried": number,
            "card": {
                "name": "Pet notes",
                "meta": "You asked",
                "plan": "Add notes for each pet and fill them in for Biscuit and Miso.",
                "done": "Pets show their notes.",
            },
        }),
    )
    .await?;
    let rows_now = today(link).await?;
    let waits = rows_now
        .iter()
        .find(|row| row.name == "Pet notes" && row.state == ItemState::Waiting);
    checks.record(
        "a tried change with its rows waits on Today as one row",
        said == "The change now waits on Today for a person's yes. Nothing changes until then."
            && rows_now.len() == before + 1
            && waits.is_some(),
    );
    let approved = match waits {
        Some(row) => approve(link, row.id).await?,
        None => false,
    };
    let read = tool(
        link,
        notices,
        "tools-tried-rows-read",
        "read",
        json!({"sql": "SELECT name, notes FROM org.pets ORDER BY id"}),
    )
    .await?;
    checks.record(
        "approving a tried change with its rows gives the structure and the rows",
        approved
            && read
                == "{\"name\":\"Biscuit\",\"notes\":\"Likes walks\"}\n{\"name\":\"Miso\",\"notes\":\"Quiet\"}",
    );
    Ok(())
}

/// The last line of what `try_change` says when a trial passed, with `number` in it.
fn tried_line(number: i64) -> String {
    format!(
        "Tried as {number}. To put it on Today call propose_change with tried set to {number}, \
         a title and a card. Do not send the scripts again."
    )
}

/// The number a trial that passed answered with, read from the last line of what
/// `try_change` said.
fn tried_number(said: &str) -> Option<i64> {
    let last = said.rsplit('\n').next()?;
    let rest = last.strip_prefix("Tried as ")?;
    let (digits, _) = rest.split_once('.')?;
    let number: i64 = digits.parse().ok()?;
    (last == tried_line(number)).then_some(number)
}

/// Knocks on the tools' door as someone who is not a session with an AI.
fn knock_as_others(port: u16, app_secret: &str, checks: &mut Checks) -> anyhow::Result<()> {
    let message = r#"{"jsonrpc":"2.0","id":1,"method":"tools/list"}"#;
    let as_app = format!("Bearer {app_secret}");
    let no_pass = knock(port, "POST", &[], message)?;
    let made_up = knock(
        port,
        "POST",
        &[("Authorization", "Bearer not-a-pass-at-all")],
        message,
    )?;
    let app = knock(port, "POST", &[("Authorization", as_app.as_str())], message)?;
    println!("without a pass: {no_pass}, {made_up}, {app}");
    checks.record(
        "the tools turn away whoever shows no pass, a made-up one or the app's own secret",
        no_pass == 401 && made_up == 401 && app == 401,
    );
    let page = knock(
        port,
        "POST",
        &[
            ("Origin", "http://example.com"),
            ("Authorization", as_app.as_str()),
        ],
        message,
    )?;
    checks.record("the tools turn away a web page", page == 403);
    let reading = knock(port, "GET", &[], "")?;
    checks.record("the tools take messages and nothing else", reading == 405);
    Ok(())
}

/// Sends one HTTP request to the tools' endpoint, and gives the status it is answered with.
fn knock(port: u16, method: &str, headers: &[(&str, &str)], body: &str) -> anyhow::Result<u16> {
    let mut stream = TcpStream::connect(("127.0.0.1", port)).context("reach the server")?;
    stream
        .set_read_timeout(Some(KNOCK_WAIT))
        .context("set how long to wait for the answer")?;
    let mut request = format!(
        "{method} /mcp HTTP/1.1\r\n\
         Host: 127.0.0.1:{port}\r\n\
         Connection: close\r\n\
         Content-Type: application/json\r\n\
         Content-Length: {}\r\n",
        body.len()
    );
    for (name, value) in headers {
        request.push_str(&format!("{name}: {value}\r\n"));
    }
    request.push_str("\r\n");
    request.push_str(body);
    stream
        .write_all(request.as_bytes())
        .context("send the request")?;
    let mut answer = String::new();
    stream
        .read_to_string(&mut answer)
        .context("read the answer")?;
    answer
        .split_whitespace()
        .nth(1)
        .and_then(|status| status.parse().ok())
        .context("the answer has no status")
}

/// Asks the stand-in for something, and gives the turn once it is over. `thread` is the
/// conversation to go on in, and `None` starts a new one.
async fn ask(
    link: &Connection,
    notices: &mut Notices,
    id: &str,
    text: &str,
    thread: Option<i64>,
) -> anyhow::Result<Turn> {
    let asked = link.call::<call::Say>(request(id, text, thread)).await?;
    reach(link, notices, asked.turn, is_over).await
}

/// Has the stand-in use one tool, in a conversation of its own, and gives the turn's last
/// words: what the tool said.
async fn tool(
    link: &Connection,
    notices: &mut Notices,
    id: &str,
    name: &str,
    arguments: Value,
) -> anyhow::Result<String> {
    let text = format!("stand-in: tool {name} {arguments}");
    let turn = ask(link, notices, id, &text, None).await?;
    Ok(words(&turn).to_string())
}

/// What Today shows right now.
async fn today(link: &Connection) -> anyhow::Result<Vec<TodayItem>> {
    Ok(link.call::<call::Today>(Nothing {}).await?.items)
}

/// Approves a row on Today as the app does, and says whether the workspace went along.
async fn approve(link: &Connection, row: i64) -> anyhow::Result<bool> {
    let decided = link
        .call::<call::Approve>(Decision { proposal: row })
        .await?;
    Ok(decided.done)
}

/// A request with these words and nothing in view.
fn request(id: &str, text: &str, thread: Option<i64>) -> Ask {
    Ask {
        request: id.to_string(),
        text: text.to_string(),
        context: Vec::new(),
        thread,
    }
}

/// A turn's last words, or nothing when it has none.
fn words(turn: &Turn) -> &str {
    turn.summary.as_deref().unwrap_or_default()
}

/// A turn's state, with what it is doing when it says so: `running workspace`.
fn step(turn: &Turn) -> String {
    match &turn.activity {
        Some(activity) => format!("{} {activity}", turn.state.code()),
        None => turn.state.code().to_string(),
    }
}

/// Whether a turn is over.
fn is_over(turn: &Turn) -> bool {
    turn.state.is_over()
}

/// How the server tells of a turn right now. `None` when it does not tell of it.
async fn turn_now(link: &Connection, turn: i64) -> anyhow::Result<Option<Turn>> {
    let status = link.call::<call::Status>(Nothing {}).await?;
    Ok(status.turns.into_iter().find(|known| known.id == turn))
}

/// Reads what the server says until the turn is told as `there` wants it. Gives every way
/// the turn was told on the way, the last one included.
async fn follow(
    notices: &mut Notices,
    turn: i64,
    there: impl Fn(&Turn) -> bool,
) -> anyhow::Result<Vec<Turn>> {
    let mut told: Vec<Turn> = Vec::new();
    let followed = tokio::time::timeout(TURN_WAIT, async {
        loop {
            match notices.recv().await {
                Some(Notice::Status(status)) => {
                    let now = status.turns.into_iter().find(|known| known.id == turn);
                    let Some(now) = now else {
                        continue;
                    };
                    let arrived = there(&now);
                    if told.last() != Some(&now) {
                        told.push(now);
                    }
                    if arrived {
                        return true;
                    }
                }
                Some(Notice::Changed) => {}
                None => return false,
            }
        }
    })
    .await
    .context("a turn did not get where it was waited for")?;
    anyhow::ensure!(followed, "the connection closed while a turn was followed");
    Ok(told)
}

/// Waits until the turn is told as `there` wants it, and gives it as it was told then.
async fn reach(
    link: &Connection,
    notices: &mut Notices,
    turn: i64,
    there: impl Fn(&Turn) -> bool,
) -> anyhow::Result<Turn> {
    // It may be there already.
    if let Some(now) = turn_now(link, turn).await?.filter(&there) {
        return Ok(now);
    }
    let mut told = follow(notices, turn, there).await?;
    told.pop()
        .context("a turn that was followed was never told")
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

/// What a server is started with: the workspace in `state_dir`, and the stand-in for an AI.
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
        "blank_server_tools_{}_{}",
        std::process::id(),
        nanos
    ))
}
