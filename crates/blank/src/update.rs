//! Finding, downloading and putting in place a newer Blank from the window's side.
//!
//! One [`UpdateState`] holds the updates for the whole app. The three steps it takes are
//! handed in as inputs so that the picture tool and proofs can use stand-ins.

use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::AtomicBool;

use blank_update::{
    CheckOutcome, CheckedDownload, DownloadError, InstallError, SelfUpdate, UpdateOffer, Version,
};
use gpui::Context;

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

/// The updates state every window shares.
pub struct UpdateState {
    steps: UpdateSteps,
    phase: UpdatePhase,
    restarting: bool,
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
            restarting: false,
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
}
