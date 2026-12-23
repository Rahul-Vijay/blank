//! Finding, downloading and putting in place a newer Blank from the window's side.
//!
//! One [`UpdateState`] holds the updates for the whole app. The three steps it takes are
//! handed in as inputs so that the picture tool and proofs can use stand-ins.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::AtomicBool;
use std::time::Duration;

use blank_update::{
    CheckOutcome, CheckedDownload, DownloadError, InstallError, SelfUpdate, UpdateOffer, Version,
};
use gpui::{App, AppContext, Context, Entity, EventEmitter, Global, Subscription, Task};

/// How long after Blank starts it checks for a newer version by itself.
const FIRST_CHECK_AFTER: Duration = Duration::from_secs(2);

/// How often Blank checks again while it stays open.
const CHECK_EVERY: Duration = Duration::from_secs(24 * 60 * 60);

/// What a window says when putting the new version in place failed.
pub const RESTART_FAILED: &str = "Blank could not restart into the new version. Try again.";

/// A step that checks the updates list for a newer Blank.
pub type CheckStep = Arc<dyn Fn() -> CheckOutcome + Send + Sync + 'static>;

/// A step that downloads a newer Blank and checks it against the list.
pub type DownloadStep = Arc<
    dyn Fn(
            &UpdateOffer,
            &mut dyn FnMut(u64, u64),
            &AtomicBool,
        ) -> Result<CheckedDownload, DownloadError>
        + Send
        + Sync
        + 'static,
>;

/// A step that puts a checked download in place and starts the new version with `reopen`.
pub type InstallStep = Arc<
    dyn Fn(&CheckedDownload, Option<&Path>) -> Result<(), InstallError> + Send + Sync + 'static,
>;

/// The three steps updating takes, and whether this copy can update itself, as inputs.
#[derive(Clone)]
pub struct UpdateSteps {
    /// Whether this copy can update itself, and how.
    pub can_update: SelfUpdate,
    /// The check step.
    pub check: CheckStep,
    /// The download step.
    pub download: DownloadStep,
    /// The step that puts the new version in place.
    pub install: InstallStep,
}

impl UpdateSteps {
    /// The real steps from `blank_update`.
    pub fn real() -> Self {
        Self {
            can_update: blank_update::can_update_self(),
            check: Arc::new(blank_update::check_for_update),
            download: Arc::new(blank_update::download),
            install: Arc::new(blank_update::install),
        }
    }
}

/// How checking for, downloading and keeping a newer Blank stands.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum UpdatePhase {
    /// This copy is not an installed copy and cannot update itself.
    NotInstalled,
    /// This copy is installed in a folder the person may not write to.
    NotWritable,
    /// Nothing known yet, or the last automatic check found nothing newer.
    #[default]
    Idle,
    /// A check is under way.
    Checking,
    /// The person asked and nothing newer was found.
    UpToDate,
    /// A newer version is being downloaded.
    Downloading { version: Version },
    /// A newer version is downloaded and checked, ready to put in place.
    Ready { version: Version },
    /// The check could not reach the updates address.
    CheckUnreachable,
    /// The check or the download failed another way.
    CheckFailed,
}

/// What a window shows about updates, as it stands now.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct UpdateStatus {
    /// How updating stands.
    pub phase: UpdatePhase,
    /// Whether a restart into the downloaded version is under way.
    pub restarting: bool,
}

/// What the updates state tells the app.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UpdateEvent {
    /// The new version is in place; Blank should quit so it starts again.
    Quit,
    /// Putting the new version in place failed.
    RestartFailed,
}

impl EventEmitter<UpdateEvent> for UpdateState {}

/// The updates state every window shares.
pub struct UpdateState {
    steps: UpdateSteps,
    phase: UpdatePhase,
    download: Option<CheckedDownload>,
    restarting: bool,
    schedule: Option<Task<()>>,
}

impl UpdateState {
    /// Creates the updates state with `steps` as its check, download and install.
    pub fn new(steps: UpdateSteps, _cx: &mut Context<Self>) -> Self {
        let phase = match &steps.can_update {
            SelfUpdate::Possible(_) => UpdatePhase::Idle,
            SelfUpdate::NotInstalled => UpdatePhase::NotInstalled,
            SelfUpdate::NotWritable => UpdatePhase::NotWritable,
        };
        Self {
            steps,
            phase,
            download: None,
            restarting: false,
            schedule: None,
        }
    }

    /// What windows show about updates now.
    pub fn status(&self) -> UpdateStatus {
        UpdateStatus {
            phase: self.phase.clone(),
            restarting: self.restarting,
        }
    }

    /// Whether this copy of Blank can update itself.
    pub fn can_update(&self) -> bool {
        matches!(self.steps.can_update, SelfUpdate::Possible(_))
    }

    /// Checks shortly after Blank starts and again every 24 hours while it stays open.
    pub fn start_automatic(&mut self, cx: &mut Context<Self>) {
        if !self.can_update() || self.schedule.is_some() {
            return;
        }
        self.schedule = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(FIRST_CHECK_AFTER).await;
            loop {
                if this
                    .update(cx, |state, cx| state.begin_check(false, cx))
                    .is_err()
                {
                    break;
                }
                cx.background_executor().timer(CHECK_EVERY).await;
            }
        }));
    }

    /// Checks for a newer Blank because the person asked. Does nothing while a check,
    /// download or restart is under way.
    pub fn check_now(&mut self, cx: &mut Context<Self>) {
        self.begin_check(true, cx);
    }

    /// Starts a check. A second request while one is under way does nothing.
    fn begin_check(&mut self, manual: bool, cx: &mut Context<Self>) {
        if !self.can_update()
            || !matches!(
                self.phase,
                UpdatePhase::Idle
                    | UpdatePhase::UpToDate
                    | UpdatePhase::CheckUnreachable
                    | UpdatePhase::CheckFailed
            )
        {
            return;
        }
        self.phase = UpdatePhase::Checking;
        cx.notify();
        let check = self.steps.check.clone();
        let task = cx.background_spawn(async move { check() });
        cx.spawn(async move |this, cx| {
            let outcome = task.await;
            this.update(cx, |state, cx| state.check_finished(outcome, manual, cx))
                .ok();
        })
        .detach();
    }

    /// Takes how checking for a newer Blank ended.
    fn check_finished(&mut self, outcome: CheckOutcome, manual: bool, cx: &mut Context<Self>) {
        match outcome {
            CheckOutcome::Available(offer) => {
                self.phase = UpdatePhase::Downloading {
                    version: offer.version.clone(),
                };
                cx.notify();
                self.begin_download(offer, cx);
            }
            CheckOutcome::UpToDate => {
                self.phase = if manual {
                    UpdatePhase::UpToDate
                } else {
                    UpdatePhase::Idle
                };
                cx.notify();
            }
            CheckOutcome::NotReachable => {
                self.phase = UpdatePhase::CheckUnreachable;
                cx.notify();
            }
            CheckOutcome::Refused => {
                self.phase = UpdatePhase::CheckFailed;
                cx.notify();
            }
        }
    }

    /// Downloads the offered update quietly, off the window's thread.
    fn begin_download(&mut self, offer: UpdateOffer, cx: &mut Context<Self>) {
        let download = self.steps.download.clone();
        let task = cx.background_spawn(async move {
            let cancel = AtomicBool::new(false);
            let mut progress = |_done: u64, _all: u64| {};
            download(&offer, &mut progress, &cancel)
        });
        cx.spawn(async move |this, cx| {
            let result = task.await;
            this.update(cx, |state, cx| state.download_finished(result, cx))
                .ok();
        })
        .detach();
    }

    /// Takes how downloading the newer Blank ended.
    fn download_finished(
        &mut self,
        result: Result<CheckedDownload, DownloadError>,
        cx: &mut Context<Self>,
    ) {
        match result {
            Ok(download) => {
                self.phase = UpdatePhase::Ready {
                    version: download.version.clone(),
                };
                self.download = Some(download);
            }
            Err(_) => {
                self.phase = UpdatePhase::CheckFailed;
            }
        }
        cx.notify();
    }

    /// Claims a restart into the downloaded version. Returns false when none is ready or
    /// a restart is already under way, so `Restart` cannot be pressed twice.
    pub fn begin_restart(&mut self, cx: &mut Context<Self>) -> bool {
        if self.restarting
            || self.download.is_none()
            || !matches!(self.phase, UpdatePhase::Ready { .. })
        {
            return false;
        }
        self.restarting = true;
        cx.notify();
        true
    }

    /// Lets go of a restart that did not start, as when the open file could not be saved.
    pub fn cancel_restart(&mut self, cx: &mut Context<Self>) {
        if self.restarting {
            self.restarting = false;
            cx.notify();
        }
    }

    /// Puts the downloaded version in place off the window's thread, reopening `reopen`
    /// after it starts. The caller has already claimed the restart with `begin_restart`.
    pub fn install(&mut self, reopen: Option<PathBuf>, cx: &mut Context<Self>) {
        if !self.restarting {
            return;
        }
        let Some(download) = self.download.clone() else {
            self.install_finished(Err(InstallError::NotInstalled), cx);
            return;
        };
        let install = self.steps.install.clone();
        let task = cx.background_spawn(async move { install(&download, reopen.as_deref()) });
        cx.spawn(async move |this, cx| {
            let result = task.await;
            this.update(cx, |state, cx| state.install_finished(result, cx))
                .ok();
        })
        .detach();
    }

    /// Takes how putting the new version in place ended.
    fn install_finished(&mut self, result: Result<(), InstallError>, cx: &mut Context<Self>) {
        match result {
            Ok(()) => {
                cx.emit(UpdateEvent::Quit);
                cx.notify();
            }
            Err(error) => {
                tracing::warn!(?error, "could not put the new version in place");
                self.restarting = false;
                cx.emit(UpdateEvent::RestartFailed);
                cx.notify();
            }
        }
    }

    /// The updates state every window shares, once `open_shared` has run.
    pub fn shared(cx: &App) -> Option<Entity<UpdateState>> {
        cx.try_global::<SharedUpdates>()
            .map(|shared| shared.updates.clone())
    }
}

/// Sets the updates state every window shares.
pub fn open_shared(cx: &mut App, steps: UpdateSteps) {
    let updates = cx.new(|cx| UpdateState::new(steps, cx));
    updates.update(cx, |updates, cx| updates.start_automatic(cx));
    let events = cx.subscribe(&updates, |_, event: &UpdateEvent, cx| {
        if matches!(event, UpdateEvent::Quit) {
            cx.quit();
        }
    });
    cx.set_global(SharedUpdates {
        updates,
        _events: events,
    });
}

/// The one updates state every window of the app shares.
struct SharedUpdates {
    updates: Entity<UpdateState>,
    _events: Subscription,
}

impl Global for SharedUpdates {}
