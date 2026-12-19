//! The workspace as the windows see it.

use std::{sync::mpsc, time::Duration};

use blank_core::{APP_ID, ListPage, ListSummary, Sheet, SheetRef, TodayItem};
use blank_db::{Database, DbConfig, Outcome};
use gpui::{App, AppContext, Context, Entity, Global, Task};

/// How many rows of a list a window reads at once.
pub const LIST_ROWS: u32 = 500;

/// The name the audit log gives to the person using this app.
const OWNER: &str = "owner";

/// How often the store looks whether a new day has begun.
const DAY_CHECK: Duration = Duration::from_secs(60);

/// How long quitting waits for a workspace that is still opening.
const OPENING_WAIT: Duration = Duration::from_secs(5);

/// Where opening the workspace stands.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Phase {
    Opening,
    Open,
    /// It could not be opened. The text says why.
    Failed(String),
}

/// The workspace's database and what the windows show from it.
pub struct Store {
    db: Option<Database>,
    /// Where the database arrives while the workspace is still opening.
    starting: Option<mpsc::Receiver<anyhow::Result<Database>>>,
    phase: Phase,
    lists: Vec<ListSummary>,
    today: Vec<TodayItem>,
    /// The day as Today's title says it. `None` until it has been read.
    day: Option<String>,
    /// The read that is under way. Dropping it stops waiting for its answer.
    reading: Option<Task<()>>,
    /// How many decisions are being carried out.
    writes: usize,
    /// Looks now and then whether a new day has begun. Stops when the workspace closes.
    _day_watch: Option<Task<()>>,
}

/// The one store every window of the app shares.
struct SharedStore(Entity<Store>);

impl Global for SharedStore {}

impl Store {
    /// Starts opening the workspace that `config` describes and returns at once.
    pub fn open(config: DbConfig, cx: &mut App) -> Entity<Store> {
        cx.new(|cx| {
            // The database is handed over through `starting`, so that quitting can wait for
            // one that is still on its way and stop it.
            let (started, starting) = mpsc::channel();
            let start = cx.background_spawn(async move {
                // With nobody left to take it, the database is dropped here and stops itself.
                started.send(Database::start(config)).ok();
            });
            cx.spawn(async move |this, cx| {
                start.await;
                this.update(cx, |store: &mut Store, cx| store.opened(cx))
                    .ok();
            })
            .detach();
            Store {
                db: None,
                starting: Some(starting),
                phase: Phase::Opening,
                lists: Vec::new(),
                today: Vec::new(),
                day: None,
                reading: None,
                writes: 0,
                _day_watch: None,
            }
        })
    }

    /// A store for a workspace that could not be opened.
    pub fn failed(reason: impl Into<String>) -> Store {
        Store {
            db: None,
            starting: None,
            phase: Phase::Failed(reason.into()),
            lists: Vec::new(),
            today: Vec::new(),
            day: None,
            reading: None,
            writes: 0,
            _day_watch: None,
        }
    }

    fn opened(&mut self, cx: &mut Context<Self>) {
        // Quitting may have taken the database already.
        let Some(result) = self
            .starting
            .take()
            .and_then(|starting| starting.try_recv().ok())
        else {
            return;
        };
        match result {
            Ok(db) => {
                tracing::info!("the workspace is open");
                self.db = Some(db);
                self.read(cx);
                self.watch_the_day(cx);
            }
            Err(error) => {
                let reason = format!("{error:#}");
                tracing::error!(%reason, "the workspace could not be opened");
                self.phase = Phase::Failed(reason);
                cx.notify();
            }
        }
    }

    /// Reads again what the windows show. Does nothing while the workspace is not open.
    pub fn read(&mut self, cx: &mut Context<Self>) {
        if self.writes > 0 {
            return;
        }
        let Some(db) = self.db.clone() else {
            return;
        };
        self.reading = Some(cx.spawn(async move |this, cx| {
            let lists = db.lists().await;
            let today = db.today().await;
            // The day is one line of context: the workspace opens without it.
            let day = match db.day().await {
                Ok(day) => Some(day),
                Err(error) => {
                    tracing::warn!("Could not read the day: {error:#}");
                    None
                }
            };
            this.update(cx, |store: &mut Store, cx| {
                store.read_done(lists, today, day, cx)
            })
            .ok();
        }));
    }

    fn read_done(
        &mut self,
        lists: anyhow::Result<Vec<ListSummary>>,
        today: anyhow::Result<Vec<TodayItem>>,
        day: Option<String>,
        cx: &mut Context<Self>,
    ) {
        self.reading = None;
        match (lists, today) {
            (Ok(lists), Ok(today)) => {
                self.lists = lists;
                self.today = today;
                self.day = day;
                self.phase = Phase::Open;
            }
            (Err(error), _) | (_, Err(error)) => {
                let reason = format!("{error:#}");
                tracing::error!(%reason, "the workspace could not be read");
                self.phase = Phase::Failed(reason);
            }
        }
        cx.notify();
    }

    /// Reads the workspace again once a new day has begun: at midnight, or when the
    /// computer wakes on a later day with the window still in front.
    fn watch_the_day(&mut self, cx: &mut Context<Self>) {
        self._day_watch = Some(cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(DAY_CHECK).await;
                let Ok(Some(db)) = this.read_with(cx, |store: &Store, _| store.db.clone()) else {
                    break;
                };
                // A day that cannot be read now is asked for again in a minute.
                let Ok(day) = db.day().await else {
                    continue;
                };
                let still_here = this.update(cx, |store: &mut Store, cx| {
                    // Only a day that is shown can be out of date.
                    let changed = store.day.as_deref().is_some_and(|shown| shown != day);
                    if changed && !store.is_busy() {
                        tracing::info!("a new day has begun, reading the workspace again");
                        store.read(cx);
                    }
                });
                if still_here.is_err() {
                    break;
                }
            }
        }));
    }

    /// The workspace's lists, in the order the top bar shows them.
    pub fn lists(&self) -> &[ListSummary] {
        &self.lists
    }

    /// Today's rows, as last read.
    pub fn today(&self) -> &[TodayItem] {
        &self.today
    }

    /// The day as Today's title says it: `Friday, December 18`. `None` until it has been read.
    pub fn day(&self) -> Option<&str> {
        self.day.as_deref()
    }

    /// Reads a list's columns and `limit` of its rows after the first `offset`, or with a
    /// `scope` those rows of that process. `None` while the workspace is not open.
    pub fn list_page(
        &self,
        id: &str,
        scope: Option<&str>,
        limit: u32,
        offset: u32,
        cx: &App,
    ) -> Option<Task<anyhow::Result<ListPage>>> {
        let db = self.db.clone()?;
        let id = id.to_string();
        let scope = scope.map(str::to_string);
        Some(cx.background_spawn(async move { db.list_page(id, scope, limit, offset).await }))
    }

    /// Reads one thing's sheet. `None` while the workspace is not open.
    pub fn sheet(&self, at: &SheetRef, cx: &App) -> Option<Task<anyhow::Result<Option<Sheet>>>> {
        let db = self.db.clone()?;
        let at = at.clone();
        Some(cx.background_spawn(async move { db.sheet(at.kind, at.key).await }))
    }

    /// Approves a prepared row, then reads the workspace again.
    pub fn approve(&mut self, id: i64, cx: &mut Context<Self>) {
        let Some(db) = self.db.clone() else {
            return;
        };
        self.write("approve", id, db.approve_proposal(id, OWNER), cx);
    }

    /// Takes an approval back, then reads the workspace again.
    pub fn undo(&mut self, id: i64, cx: &mut Context<Self>) {
        let Some(db) = self.db.clone() else {
            return;
        };
        self.write("undo", id, db.undo_proposal(id, OWNER), cx);
    }

    fn write(
        &mut self,
        what: &'static str,
        id: i64,
        work: impl Future<Output = anyhow::Result<Outcome>> + 'static,
        cx: &mut Context<Self>,
    ) {
        self.writes += 1;
        // A read that started before this decision would show the row as it was.
        self.reading = None;
        cx.spawn(async move |this, cx| {
            match work.await {
                Ok(Outcome::Done) => {}
                Ok(Outcome::Failed(_)) => {
                    tracing::warn!(what, id, "the workspace refused a decision")
                }
                Err(error) => {
                    tracing::error!(what, id, reason = %format!("{error:#}"), "a decision could not be carried out")
                }
            }
            this.update(cx, |store: &mut Store, cx| store.written(cx))
                .ok();
        })
        .detach();
    }

    fn written(&mut self, cx: &mut Context<Self>) {
        self.writes -= 1;
        self.read(cx);
    }

    /// Whether a read or a decision is still under way.
    pub fn is_busy(&self) -> bool {
        self.reading.is_some() || self.writes > 0
    }

    pub fn phase(&self) -> &Phase {
        &self.phase
    }

    /// Stops the database. Blocks for about a second, and for a few more when the workspace
    /// is still opening: its database is waited for, so that it is not left running.
    pub fn close(&mut self) {
        self.reading = None;
        self._day_watch = None;
        if let Some(starting) = self.starting.take()
            && let Ok(Ok(db)) = starting.recv_timeout(OPENING_WAIT)
        {
            self.db = Some(db);
        }
        if let Some(db) = self.db.take() {
            match db.stop() {
                Ok(()) => tracing::info!("the workspace is closed"),
                Err(error) => {
                    tracing::error!(reason = %format!("{error:#}"), "the workspace did not close cleanly")
                }
            }
        }
    }

    /// The store every window shares, once `open_shared` has run.
    pub fn shared(cx: &App) -> Option<Entity<Store>> {
        cx.try_global::<SharedStore>()
            .map(|shared| shared.0.clone())
    }
}

/// Opens the app's own workspace, shares it with every window and closes it when the app quits.
pub fn open_shared(cx: &mut App) {
    let store = match DbConfig::for_app(APP_ID) {
        Ok(mut config) => {
            if let Some(state_dir) = std::env::var_os("BLANK_STATE_DIR")
                && !state_dir.is_empty()
            {
                config.state_dir = std::path::PathBuf::from(state_dir);
            }
            Store::open(config, cx)
        }
        Err(error) => cx.new(|_| Store::failed(format!("{error:#}"))),
    };
    cx.set_global(SharedStore(store.clone()));
    cx.on_app_quit(move |cx| {
        store.update(cx, |store, _| store.close());
        async {}
    })
    .detach();
}
