//! The workspace as the windows see it.

use blank_core::APP_ID;
use blank_db::{Database, DbConfig};
use gpui::{App, AppContext, Context, Entity, Global};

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
    phase: Phase,
}

/// The one store every window of the app shares.
struct SharedStore(Entity<Store>);

impl Global for SharedStore {}

impl Store {
    /// Starts opening the workspace that `config` describes and returns at once.
    pub fn open(config: DbConfig, cx: &mut App) -> Entity<Store> {
        cx.new(|cx| {
            let start = cx.background_spawn(async move { Database::start(config) });
            cx.spawn(async move |this, cx| {
                let result = start.await;
                this.update(cx, |store: &mut Store, cx| store.opened(result, cx))
                    .ok();
            })
            .detach();
            Store {
                db: None,
                phase: Phase::Opening,
            }
        })
    }

    /// A store for a workspace that could not be opened.
    pub fn failed(reason: impl Into<String>) -> Store {
        Store {
            db: None,
            phase: Phase::Failed(reason.into()),
        }
    }

    fn opened(&mut self, result: anyhow::Result<Database>, cx: &mut Context<Self>) {
        match result {
            Ok(db) => {
                tracing::info!("the workspace is open");
                self.db = Some(db);
                self.phase = Phase::Open;
            }
            Err(error) => {
                let reason = format!("{error:#}");
                tracing::error!(%reason, "the workspace could not be opened");
                self.phase = Phase::Failed(reason);
            }
        }
        cx.notify();
    }

    pub fn phase(&self) -> &Phase {
        &self.phase
    }

    /// Stops the database. Blocks for about a second.
    pub fn close(&mut self) {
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
