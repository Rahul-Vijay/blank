use std::fmt;

use blank_core::{APP_VERSION, AiChoice, AiState, Named, Settings};
use blank_theme::{ActiveTheme, ThemeMode};
use blank_ui::{
    BackLink, Button, Mark, MarkKind, PickChoice, Segmented, SegmentedEvent, TextStyles,
    WorkingRing, WorkingRingSize, sizes,
};
use gpui::{
    Context, Div, Entity, EventEmitter, FocusHandle, FontWeight, Hsla, IntoElement, Render,
    ScrollHandle, SharedString, Subscription, Window, div, prelude::*, px, transparent_black,
};

/// The width of the column every Settings row's label fills, wide enough for the longest
/// label Settings has.
const LABEL_COLUMN_WIDTH: f32 = 52.0;

/// The room a choice's box leaves to the left of its words, from its border and side
/// padding.
const CHOICE_BOX_INSET: f32 = 9.0;

/// A part of setting the AI up.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SetupStep {
    /// Installing the AI's program.
    Installing,
    /// Signing in to the AI.
    SigningIn,
}

/// Why a part of setting the AI up did not get through.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SetupFailureReason {
    /// It could not be started.
    CouldNotStart,
    /// It failed.
    Failed,
    /// It took too long and was stopped.
    TookTooLong,
}

/// A part of setting the AI up that did not get through, and why.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SetupFailure {
    /// The part that did not get through.
    pub step: SetupStep,
    /// Why it did not get through.
    pub reason: SetupFailureReason,
}

/// What the Settings view tells the window.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SettingsEvent {
    /// The back link was clicked.
    Back,
    /// `Check again` was clicked.
    CheckAgain,
    /// `Open the setup page` was clicked. Carries the address.
    OpenSetupPage(String),
    /// `Set up` or `Sign in` was clicked.
    SetUp,
    /// `Cancel` was clicked.
    Cancel,
    /// `Sign out` was clicked.
    SignOut,
    /// A model or effort was chosen. Carries both choices to keep.
    SetAi(AiChoice),
    /// `Light` or `Dark` was chosen.
    ChooseLook(ThemeMode),
}

/// The choices an AI offers and the ones a person chose, as the server sent them.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SettingsChoices {
    /// The models the AI offers. Empty leaves the Model row out.
    pub models: Vec<Named>,
    /// The efforts the AI offers. Empty leaves the Effort row out.
    pub efforts: Vec<Named>,
    /// The chosen model's id, or `None` for the AI's own choice.
    pub model: Option<String>,
    /// The chosen effort's id, or `None` for the AI's own choice.
    pub effort: Option<String>,
    /// The server's own version. `None` shows the app's own version.
    pub version: Option<String>,
}

impl SettingsChoices {
    /// The choices and chosen ids in a settings answer from the server.
    fn from_settings(settings: Settings) -> Self {
        Self {
            models: settings.ai.models,
            efforts: settings.ai.efforts,
            model: settings.ai.model,
            effort: settings.ai.effort,
            version: Some(settings.version),
        }
    }
}

/// A row in Settings whose choice the server keeps.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ChoiceRow {
    /// The model row.
    Model,
    /// The effort row.
    Effort,
}

/// A choice sent to the server and not answered yet.
struct Saving {
    row: ChoiceRow,
    choice: AiChoice,
}

/// The signed-in Blank account as Settings shows it. It has no `Debug` that prints its
/// words, so that the email and name are never printed by accident.
#[derive(Clone, PartialEq, Eq)]
pub struct AccountDetails {
    /// The account's email, when known.
    pub email: Option<String>,
    /// The account's name, when known.
    pub name: Option<String>,
}

impl fmt::Debug for AccountDetails {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("AccountDetails")
    }
}

/// The values the Settings view shows, given again whenever the store changes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SettingsValues {
    /// Whether Blank is connected to its server.
    pub connected: bool,
    /// How the AI stands, once the server has said.
    pub ai: Option<AiDetails>,
    /// The signed-in Blank account, when sign-in is asked for and someone is signed in.
    pub account: Option<AccountDetails>,
    /// Whether an ask to look again is under way.
    pub checking: bool,
    /// Whether Blank can install this AI by itself.
    pub can_install: bool,
    /// Whether Blank can start this AI's sign-in by itself.
    pub can_sign_in: bool,
    /// The part of a set-up under way now, when one is.
    pub setup: Option<SetupStep>,
    /// The part of the last set-up that did not get through, when one did not.
    pub failure: Option<SetupFailure>,
    /// Whether an ask to start a set-up is under way.
    pub starting: bool,
    /// Whether an ask to stop a set-up is under way.
    pub cancelling: bool,
}

/// What the Settings view is told about the AI.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AiDetails {
    /// The AI's name as a person knows it.
    pub name: String,
    /// The AI's version, when it is known.
    pub version: Option<String>,
    /// How it stands.
    pub state: AiState,
    /// The line a person types to sign in, when there is one.
    pub sign_in: Option<String>,
    /// The address of its setup page, when there is one.
    pub setup_url: Option<String>,
}

/// The choices the AI control shows: the AI's own choice first, then each offered one.
fn ai_choice_entries(ai_name: &str, offered: &[Named]) -> Vec<PickChoice> {
    let mut entries = Vec::with_capacity(offered.len() + 1);
    entries.push(PickChoice::new(
        String::new(),
        format!("Let {ai_name} choose"),
    ));
    for item in offered {
        entries.push(PickChoice::new(item.id.clone(), item.name.clone()));
    }
    entries
}

/// The setup address, only when it begins with `https://`. Anything else counts as none.
fn setup_address(address: Option<&str>) -> Option<&str> {
    address.filter(|raw| raw.starts_with("https://"))
}

/// The first line Settings shows for the AI standing in `state`.
pub(crate) fn state_line(name: &str, state: AiState) -> String {
    match state {
        AiState::Ready => "Connected and ready.".to_string(),
        AiState::NotSignedIn => "Not signed in.".to_string(),
        AiState::NotInstalled => "Not installed on this computer.".to_string(),
        AiState::Unknown => format!("Blank could not tell whether {name} is ready."),
    }
}

/// The line Settings shows when setting the AI up failed in `step` for `reason`.
pub(crate) fn failure_line(name: &str, step: SetupStep, reason: SetupFailureReason) -> String {
    match (step, reason) {
        (SetupStep::Installing, SetupFailureReason::CouldNotStart) => {
            "Blank could not start the installer.".to_string()
        }
        (SetupStep::Installing, SetupFailureReason::Failed) => {
            format!("Blank could not install {name}.")
        }
        (SetupStep::Installing, SetupFailureReason::TookTooLong) => {
            format!("Installing {name} took too long and was stopped.")
        }
        (SetupStep::SigningIn, SetupFailureReason::CouldNotStart) => {
            "Blank could not start the sign-in.".to_string()
        }
        (SetupStep::SigningIn, SetupFailureReason::Failed) => {
            "The sign-in did not finish.".to_string()
        }
        (SetupStep::SigningIn, SetupFailureReason::TookTooLong) => {
            "The sign-in took too long and was stopped.".to_string()
        }
    }
}

/// The mark at the left of the AI's row.
enum RowMark {
    /// One of the still shapes.
    Still(MarkKind),
    /// The turning ring that shows a set-up or a check under way.
    Working,
}

/// Settings: how the AI on this computer stands and what to do about it.
pub struct SettingsView {
    /// The name of the place the back link returns to.
    back: SharedString,
    values: SettingsValues,
    scroll: ScrollHandle,
    /// The server's choices for the AI, once they have been read.
    choices: Option<SettingsChoices>,
    /// The choice sent to the server and not answered yet.
    saving: Option<Saving>,
    /// The row whose last save was refused.
    failed: Option<ChoiceRow>,
    /// Whether the choices are being read from the server.
    loading: bool,
    /// Whether a failed read of the choices was already reported since one last worked.
    read_failure_warned: bool,
    /// The choices of model.
    model: Entity<Segmented>,
    _model_event: Subscription,
    /// The choices of effort.
    effort: Entity<Segmented>,
    _effort_event: Subscription,
    /// Tab stops of the model choices, the first being the AI's own choice.
    model_handles: Vec<FocusHandle>,
    /// Tab stops of the effort choices, the first being the AI's own choice.
    effort_handles: Vec<FocusHandle>,
    /// Tab stops of the window's light and dark choices.
    look_handles: Vec<FocusHandle>,
    /// The view itself, which holds the keyboard when Settings opens.
    focus_handle: FocusHandle,
    /// Whether the view has taken the keyboard for itself when it opened.
    focus_placed: bool,
}

impl EventEmitter<SettingsEvent> for SettingsView {}

impl SettingsView {
    /// A Settings view whose back link names `back`. Until it is given values it shows that
    /// Blank is not connected.
    pub fn new(back: impl Into<SharedString>, cx: &mut Context<Self>) -> Self {
        let model = cx.new(Segmented::new);
        let model_event = cx.subscribe(&model, |this, _, event: &SegmentedEvent, cx| {
            let SegmentedEvent::Picked(key) = event;
            let value = (!key.is_empty()).then(|| key.to_string());
            this.choose_model(value, cx);
        });
        let effort = cx.new(Segmented::new);
        let effort_event = cx.subscribe(&effort, |this, _, event: &SegmentedEvent, cx| {
            let SegmentedEvent::Picked(key) = event;
            let value = (!key.is_empty()).then(|| key.to_string());
            this.choose_effort(value, cx);
        });
        Self {
            back: back.into(),
            values: SettingsValues {
                connected: false,
                ai: None,
                account: None,
                checking: false,
                can_install: false,
                can_sign_in: false,
                setup: None,
                failure: None,
                starting: false,
                cancelling: false,
            },
            scroll: ScrollHandle::new(),
            choices: None,
            saving: None,
            failed: None,
            loading: false,
            read_failure_warned: false,
            model,
            _model_event: model_event,
            effort,
            _effort_event: effort_event,
            model_handles: Vec::new(),
            effort_handles: Vec::new(),
            look_handles: Vec::new(),
            focus_handle: cx.focus_handle(),
            focus_placed: false,
        }
    }

    /// Shows freshly given values.
    pub fn show(&mut self, values: SettingsValues, cx: &mut Context<Self>) {
        self.values = values;
        self.sync_model_control(cx);
        self.sync_effort_control(cx);
        cx.notify();
    }

    /// The values the view holds, as last shown.
    pub fn values(&self) -> &SettingsValues {
        &self.values
    }

    /// Shows the choices and chosen model and effort the server sent.
    pub fn show_choices(&mut self, settings: Settings, cx: &mut Context<Self>) {
        self.choices = Some(SettingsChoices::from_settings(settings));
        self.saving = None;
        self.failed = None;
        self.loading = false;
        self.read_failure_warned = false;
        self.sync_model_control(cx);
        self.sync_effort_control(cx);
        cx.notify();
    }

    /// Shows the choices and chosen model and effort directly, for a picture or a view
    /// without a server.
    pub fn show_choice_values(&mut self, choices: SettingsChoices, cx: &mut Context<Self>) {
        self.choices = Some(choices);
        self.saving = None;
        self.failed = None;
        self.loading = false;
        self.read_failure_warned = false;
        self.sync_model_control(cx);
        self.sync_effort_control(cx);
        cx.notify();
    }

    /// Puts the keyboard on one choice of `row`, for a picture.
    pub fn focus_choice(
        &mut self,
        row: ChoiceRow,
        index: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.ensure_handles(cx);
        let handle = match row {
            ChoiceRow::Model => self.model_handles.get(index),
            ChoiceRow::Effort => self.effort_handles.get(index),
        }
        .cloned();
        if let Some(handle) = handle {
            self.focus_placed = true;
            window.focus(&handle, cx);
        }
    }

    /// Whether the view still waits for the server's choices to be read.
    pub fn needs_settings(&self) -> bool {
        self.choices.is_none() && !self.loading
    }

    /// Says that reading the choices from the server has begun.
    pub fn loading_settings(&mut self) {
        self.loading = true;
    }

    /// Says that reading the choices from the server did not finish. Answers whether this is
    /// the first failure since a read last worked.
    pub fn settings_failed(&mut self, cx: &mut Context<Self>) -> bool {
        self.loading = false;
        let first = !self.read_failure_warned;
        self.read_failure_warned = true;
        cx.notify();
        first
    }

    /// Shows that the server refused the last choice or could not be reached: the row goes
    /// back to what held before and shows the red line under it.
    pub fn save_failed(&mut self, cx: &mut Context<Self>) {
        if let Some(saving) = self.saving.take() {
            self.failed = Some(saving.row);
        }
        self.sync_model_control(cx);
        self.sync_effort_control(cx);
        cx.notify();
    }

    /// Shows the refusal under `row`, for a picture.
    pub fn refuse_choice(&mut self, row: ChoiceRow, cx: &mut Context<Self>) {
        self.saving = None;
        self.failed = Some(row);
        self.sync_model_control(cx);
        self.sync_effort_control(cx);
        cx.notify();
    }

    /// The model and effort to show: the choice being saved when there is one, else the one
    /// that holds.
    fn shown_ai_choices(&self) -> (Option<String>, Option<String>) {
        if let Some(saving) = &self.saving {
            return (saving.choice.model.clone(), saving.choice.effort.clone());
        }
        match &self.choices {
            Some(choices) => (choices.model.clone(), choices.effort.clone()),
            None => (None, None),
        }
    }

    /// Picks `model` and sends both choices to the server.
    fn choose_model(&mut self, model: Option<String>, cx: &mut Context<Self>) {
        if self.saving.is_some() {
            self.sync_model_control(cx);
            return;
        }
        let Some(choices) = &self.choices else {
            return;
        };
        let effort = choices.effort.clone();
        let current = choices.model.clone();
        if current == model {
            self.failed = None;
            cx.notify();
            return;
        }
        let choice = AiChoice { model, effort };
        self.failed = None;
        self.saving = Some(Saving {
            row: ChoiceRow::Model,
            choice: choice.clone(),
        });
        cx.emit(SettingsEvent::SetAi(choice));
        cx.notify();
    }

    /// Picks `mode` for the look of the window.
    fn choose_look(&mut self, mode: ThemeMode, cx: &mut Context<Self>) {
        if cx.theme().mode != mode {
            cx.emit(SettingsEvent::ChooseLook(mode));
        }
    }

    /// Picks `effort` and sends both choices to the server.
    fn choose_effort(&mut self, effort: Option<String>, cx: &mut Context<Self>) {
        if self.saving.is_some() {
            self.sync_effort_control(cx);
            return;
        }
        let Some(choices) = &self.choices else {
            return;
        };
        let model = choices.model.clone();
        let current = choices.effort.clone();
        if current == effort {
            self.failed = None;
            cx.notify();
            return;
        }
        let choice = AiChoice { model, effort };
        self.failed = None;
        self.saving = Some(Saving {
            row: ChoiceRow::Effort,
            choice: choice.clone(),
        });
        cx.emit(SettingsEvent::SetAi(choice));
        cx.notify();
    }

    /// Makes one tab stop for each choice that is shown.
    fn ensure_handles(&mut self, cx: &mut Context<Self>) {
        let (models, efforts) = self.choices.as_ref().map_or((0, 0), |choices| {
            (
                if choices.models.is_empty() {
                    0
                } else {
                    choices.models.len() + 1
                },
                if choices.efforts.is_empty() {
                    0
                } else {
                    choices.efforts.len() + 1
                },
            )
        });
        Self::fit_handles(&mut self.model_handles, models, cx);
        Self::fit_handles(&mut self.effort_handles, efforts, cx);
        Self::fit_handles(&mut self.look_handles, 2, cx);
    }

    /// Grows or shrinks `handles` to `count` tab stops.
    fn fit_handles(handles: &mut Vec<FocusHandle>, count: usize, cx: &mut Context<Self>) {
        while handles.len() < count {
            handles.push(cx.focus_handle().tab_stop(true));
        }
        handles.truncate(count);
    }

    /// The box of a Settings row that shows a label and its choices. Its room above and
    /// below is equal, so a single-line row stands 68 pt tall and the second line of Effort
    /// makes that row taller by itself.
    fn choice_row_base(&self, cx: &mut Context<Self>) -> Div {
        let colors = cx.theme().colors;
        div()
            .flex_none()
            .flex()
            .items_start()
            .gap(px(24.0))
            .min_h(px(68.0))
            .py(px(17.5))
            .px(px(26.0))
            .border_b_1()
            .border_color(colors.line)
    }

    /// The strong label at the left of a Settings row, filling one fixed column so every
    /// row's value starts at the same line. Its top margin drops it onto the first line of a
    /// value block beside it.
    fn choice_row_label(&self, label: &str, cx: &mut Context<Self>) -> Div {
        let colors = cx.theme().colors;
        div()
            .flex_none()
            .w(px(LABEL_COLUMN_WIDTH))
            .whitespace_nowrap()
            .mt(px(5.0))
            .text_body()
            .text_color(colors.soft)
            .child(label.to_string())
    }

    /// A part heading above a group of Settings rows.
    fn part_heading(&self, title: &str, cx: &mut Context<Self>) -> Div {
        let colors = cx.theme().colors;
        div()
            .flex_none()
            .flex()
            .items_baseline()
            .pt(px(16.0))
            .px(px(26.0))
            .pb(px(8.0))
            .border_b_1()
            .border_color(colors.line)
            .child(
                div()
                    .text_meta()
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(colors.soft)
                    .child(title.to_string()),
            )
    }

    /// The red line under a row whose save was refused.
    fn save_failed_line(&self, cx: &mut Context<Self>) -> Div {
        let colors = cx.theme().colors;
        div()
            .text_body()
            .text_color(colors.bad)
            .child("Blank could not save that. Try again.")
    }

    /// The words of one choice, with the 1 px ink line under it when it is `chosen`.
    fn choice_words(&self, label: String, chosen: bool, cx: &mut Context<Self>) -> Div {
        let colors = cx.theme().colors;
        div()
            .border_b_1()
            .border_color(if chosen {
                colors.ink
            } else {
                transparent_black()
            })
            .child(label)
    }

    /// The box around one choice: the pick-list's focus border and colour when it holds the
    /// keyboard, and no box at all otherwise. Its room above and below the words is equal,
    /// counting the line under a chosen word.
    fn choice_box(&self, chosen: bool, focused: bool, cx: &mut Context<Self>) -> Div {
        let colors = cx.theme().colors;
        div()
            .flex_none()
            .flex()
            .items_center()
            .px(px(8.0))
            .pt(px(5.0))
            .pb(px(4.0))
            .rounded(px(sizes::CORNER_CONTROL))
            .border_1()
            .border_color(if focused {
                colors.focus
            } else {
                transparent_black()
            })
            .when(focused, |this| this.bg(colors.field))
            .text_body()
            .text_color(if chosen { colors.ink } else { colors.soft })
    }

    /// One row of the AI's plain text choices, with `shown` marked.
    fn ai_choices_row(
        &self,
        entries: Vec<(Option<String>, String)>,
        shown: Option<String>,
        row: ChoiceRow,
        handles: Vec<Option<FocusHandle>>,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Div {
        let colors = cx.theme().colors;
        let locked = self.saving.is_some();
        let mut choices = div()
            .flex()
            .items_center()
            .gap(px(16.0))
            .ml(px(-CHOICE_BOX_INSET));
        for (index, (value, label)) in entries.into_iter().enumerate() {
            let chosen = shown == value;
            let handle = handles.get(index).cloned().flatten();
            let focused = handle
                .as_ref()
                .is_some_and(|handle| handle.is_focused(window));
            let mut element = self
                .choice_box(chosen, focused, cx)
                .id((
                    match row {
                        ChoiceRow::Model => "settings-model-choice",
                        ChoiceRow::Effort => "settings-effort-choice",
                    },
                    index,
                ))
                .when(!chosen && !locked, |this| {
                    this.hover(move |style| style.text_color(colors.ink))
                })
                .child(self.choice_words(label, chosen, cx));
            if let Some(handle) = handle.clone() {
                element = element.track_focus(&handle);
                if !locked {
                    let click_value = value.clone();
                    let key_value = value;
                    let click_handle = handle.clone();
                    element = element
                        .cursor_pointer()
                        .on_click(cx.listener(move |this, _, window, cx| {
                            window.focus(&click_handle, cx);
                            match row {
                                ChoiceRow::Model => this.choose_model(click_value.clone(), cx),
                                ChoiceRow::Effort => this.choose_effort(click_value.clone(), cx),
                            }
                        }))
                        .on_key_down(cx.listener(
                            move |this, event: &gpui::KeyDownEvent, window, cx| {
                                let key = event.keystroke.key.as_str();
                                if key == "tab" {
                                    cx.stop_propagation();
                                    if event.keystroke.modifiers.shift {
                                        window.focus_prev(cx);
                                    } else {
                                        window.focus_next(cx);
                                    }
                                } else if key == "enter"
                                    || key == "space"
                                    || event.keystroke.key_char.as_deref() == Some(" ")
                                {
                                    cx.stop_propagation();
                                    match row {
                                        ChoiceRow::Model => {
                                            this.choose_model(key_value.clone(), cx)
                                        }
                                        ChoiceRow::Effort => {
                                            this.choose_effort(key_value.clone(), cx)
                                        }
                                    }
                                }
                            },
                        ));
                } else {
                    element = element.on_key_down(cx.listener(
                        move |_, event: &gpui::KeyDownEvent, window, cx| {
                            let key = event.keystroke.key.as_str();
                            if key == "tab" {
                                cx.stop_propagation();
                                if event.keystroke.modifiers.shift {
                                    window.focus_prev(cx);
                                } else {
                                    window.focus_next(cx);
                                }
                            } else if key == "enter"
                                || key == "space"
                                || event.keystroke.key_char.as_deref() == Some(" ")
                            {
                                cx.stop_propagation();
                            }
                        },
                    ));
                }
            }
            choices = choices.child(element);
        }
        choices
    }

    /// Shows the model choices and chosen one in the model control.
    fn sync_model_control(&mut self, cx: &mut Context<Self>) {
        let Some(choices) = self.choices.clone() else {
            return;
        };
        let ai_name = self
            .values
            .ai
            .as_ref()
            .map(|ai| ai.name.as_str())
            .unwrap_or("the AI");
        let (shown, _) = self.shown_ai_choices();
        let entries = ai_choice_entries(ai_name, &choices.models);
        let chosen: SharedString = shown.unwrap_or_default().into();
        self.model.update(cx, |model, cx| {
            model.set_choices(entries, cx);
            model.set_chosen(Some(chosen), cx);
        });
    }

    /// Shows the effort choices and chosen one in the effort control.
    fn sync_effort_control(&mut self, cx: &mut Context<Self>) {
        let Some(choices) = self.choices.clone() else {
            return;
        };
        let ai_name = self
            .values
            .ai
            .as_ref()
            .map(|ai| ai.name.as_str())
            .unwrap_or("the AI");
        let (_, shown) = self.shown_ai_choices();
        let entries = ai_choice_entries(ai_name, &choices.efforts);
        let chosen: SharedString = shown.unwrap_or_default().into();
        self.effort.update(cx, |effort, cx| {
            effort.set_choices(entries, cx);
            effort.set_chosen(Some(chosen), cx);
        });
    }

    /// The `Model` row: the AI's own choice first, then each model it offers.
    fn model_row(&self, cx: &mut Context<Self>) -> Div {
        if self.choices.is_none() {
            return div();
        }
        let mut content = div()
            .flex()
            .flex_col()
            .gap(px(4.0))
            .child(self.model.clone());
        if self.failed == Some(ChoiceRow::Model) {
            content = content.child(self.save_failed_line(cx));
        }
        self.choice_row_base(cx)
            .child(self.choice_row_label("Model", cx))
            .child(content)
    }

    /// The `Window` row: two plain text choices, light and dark.
    fn look_row(&self, window: &Window, cx: &mut Context<Self>) -> Div {
        let colors = cx.theme().colors;
        let current = cx.theme().mode;
        let mut choices = div()
            .flex()
            .items_center()
            .gap(px(16.0))
            .ml(px(-CHOICE_BOX_INSET));
        for (index, (mode, label)) in [(ThemeMode::Light, "Light"), (ThemeMode::Dark, "Dark")]
            .into_iter()
            .enumerate()
        {
            let chosen = current == mode;
            let handle = self.look_handles.get(index).cloned();
            let focused = handle
                .as_ref()
                .is_some_and(|handle| handle.is_focused(window));
            let mut element = self
                .choice_box(chosen, focused, cx)
                .id(("settings-look-choice", index))
                .when(!chosen, |this| {
                    this.hover(move |style| style.text_color(colors.ink))
                })
                .child(self.choice_words(label.to_string(), chosen, cx));
            if let Some(handle) = handle.clone() {
                let click_handle = handle.clone();
                element = element
                    .track_focus(&handle)
                    .cursor_pointer()
                    .on_click(cx.listener(move |this, _, window, cx| {
                        window.focus(&click_handle, cx);
                        this.choose_look(mode, cx);
                    }))
                    .on_key_down(cx.listener(
                        move |this, event: &gpui::KeyDownEvent, window, cx| {
                            let key = event.keystroke.key.as_str();
                            if key == "tab" {
                                cx.stop_propagation();
                                if event.keystroke.modifiers.shift {
                                    window.focus_prev(cx);
                                } else {
                                    window.focus_next(cx);
                                }
                            } else if key == "enter"
                                || key == "space"
                                || event.keystroke.key_char.as_deref() == Some(" ")
                            {
                                cx.stop_propagation();
                                this.choose_look(mode, cx);
                            }
                        },
                    ));
            }
            choices = choices.child(element);
        }
        self.choice_row_base(cx)
            .child(self.choice_row_label("Window", cx))
            .child(choices)
    }

    /// The `Blank` row: the version of Blank this window is talking to.
    fn about_row(&self, cx: &mut Context<Self>) -> Div {
        let colors = cx.theme().colors;
        let version = self
            .choices
            .as_ref()
            .and_then(|choices| choices.version.as_deref())
            .unwrap_or(APP_VERSION);
        self.choice_row_base(cx)
            .child(self.choice_row_label("Blank", cx))
            .child(
                div()
                    .flex()
                    .items_center()
                    .min_h(px(32.0))
                    .text_body()
                    .text_color(colors.ink)
                    .child(format!("Version {version}")),
            )
    }

    /// The `Account` section: the signed-in account's email and name, and `Sign out`.
    fn account_section(&self, cx: &mut Context<Self>) -> Div {
        let colors = cx.theme().colors;
        let Some(account) = &self.values.account else {
            return div();
        };
        let mut words = div().flex().flex_col().flex_1().min_w_0().mt(px(6.0));
        match (&account.email, &account.name) {
            (Some(email), name) => {
                words = words.child(
                    div()
                        .text_body()
                        .text_color(colors.ink)
                        .child(email.clone()),
                );
                if let Some(name) = name {
                    words = words.child(
                        div()
                            .mt(px(2.0))
                            .text_meta()
                            .text_color(colors.soft)
                            .child(name.clone()),
                    );
                }
            }
            (None, Some(name)) => {
                words = words.child(div().text_body().text_color(colors.ink).child(name.clone()));
            }
            (None, None) => {
                words = words.child(
                    div()
                        .text_body()
                        .text_color(colors.soft)
                        .child("Signed in."),
                );
            }
        }
        let sign_out = Button::new("settings-sign-out", "Sign out")
            .on_click(cx.listener(|_, _, _, cx| cx.emit(SettingsEvent::SignOut)));
        self.choice_row_base(cx)
            .child(words)
            .child(div().flex_none().child(sign_out))
    }

    /// The `Effort` row: the AI's own choice first, then each effort it offers, with the
    /// quiet line that says what effort costs.
    fn effort_row(&self, window: &Window, cx: &mut Context<Self>) -> Div {
        let Some(choices) = self.choices.clone() else {
            return div();
        };
        let colors = cx.theme().colors;
        let (_, shown_effort) = self.shown_ai_choices();
        let ai_name = self
            .values
            .ai
            .as_ref()
            .map(|ai| ai.name.clone())
            .unwrap_or_else(|| "the AI".to_string());
        let mut entries: Vec<(Option<String>, String)> =
            Vec::with_capacity(choices.efforts.len() + 1);
        entries.push((None, format!("Let {ai_name} choose")));
        for effort in &choices.efforts {
            entries.push((Some(effort.id.clone()), effort.name.clone()));
        }
        let handles: Vec<Option<FocusHandle>> = (0..entries.len())
            .map(|index| self.effort_handles.get(index).cloned())
            .collect();
        let choices_row = self.ai_choices_row(
            entries,
            shown_effort,
            ChoiceRow::Effort,
            handles,
            window,
            cx,
        );
        let mut content = div()
            .flex()
            .flex_col()
            .gap(px(4.0))
            .child(choices_row)
            .child(
                div()
                    .text_meta()
                    .text_color(colors.soft)
                    .child("More effort gives better work and takes longer."),
            );
        if self.failed == Some(ChoiceRow::Effort) {
            content = content.child(self.save_failed_line(cx));
        }
        self.choice_row_base(cx)
            .child(self.choice_row_label("Effort", cx))
            .child(content)
    }

    /// A `Check again` button. While a look again is under way it reads `Checking` and is
    /// disabled. With `text`, it is the quiet link style.
    fn check_again(&self, text: bool, cx: &mut Context<Self>) -> Button {
        let mut button = Button::new(
            "settings-check-again",
            if self.values.checking {
                "Checking"
            } else {
                "Check again"
            },
        )
        .disabled(self.values.checking)
        .on_click(cx.listener(|_, _, _, cx| cx.emit(SettingsEvent::CheckAgain)));
        if text {
            button = button.text();
        }
        button
    }

    /// The button that opens the AI's setup page.
    fn open_setup_page(&self, address: &str, cx: &mut Context<Self>) -> Button {
        let address = address.to_string();
        Button::new("settings-open-setup-page", "Open the setup page").on_click(
            cx.listener(move |_, _, _, cx| cx.emit(SettingsEvent::OpenSetupPage(address.clone()))),
        )
    }

    /// The `Set up` or `Sign in` button, whichever `label` names. It is the filled style. While
    /// an ask to start is under way it reads `Starting` and is disabled.
    fn set_up(&self, label: &'static str, cx: &mut Context<Self>) -> Button {
        Button::new(
            "settings-set-up",
            if self.values.starting {
                "Starting"
            } else {
                label
            },
        )
        .disabled(self.values.starting)
        .on_click(cx.listener(|_, _, _, cx| cx.emit(SettingsEvent::SetUp)))
    }

    /// The `Cancel` button, the quiet text style. While an ask to stop is under way it reads
    /// `Cancelling` and is disabled.
    fn cancel(&self, cx: &mut Context<Self>) -> Button {
        Button::new(
            "settings-cancel",
            if self.values.cancelling {
                "Cancelling"
            } else {
                "Cancel"
            },
        )
        .text()
        .disabled(self.values.cancelling)
        .on_click(cx.listener(|_, _, _, cx| cx.emit(SettingsEvent::Cancel)))
    }

    /// Help under the second line: a sentence, then a line to type in its own box when there is
    /// one, then a note when there is one.
    fn help(
        &self,
        sentence: &str,
        line: Option<&str>,
        note: Option<&str>,
        cx: &mut Context<Self>,
    ) -> Div {
        let colors = cx.theme().colors;
        let mut help = div()
            .flex()
            .flex_col()
            .mt(px(8.0))
            .max_w(px(560.0))
            .text_body()
            .text_color(colors.soft)
            .child(sentence.to_string());
        if let Some(line) = line {
            help = help.child(
                div()
                    .self_start()
                    .mt(px(8.0))
                    .py(px(6.0))
                    .px(px(10.0))
                    .rounded(px(sizes::CORNER_CONTROL))
                    .border_1()
                    .border_color(colors.line)
                    .bg(colors.field)
                    .whitespace_nowrap()
                    .text_strong()
                    .text_color(colors.ink)
                    .child(line.to_string()),
            );
        }
        if let Some(note) = note {
            help = help.child(
                div()
                    .mt(px(8.0))
                    .text_meta()
                    .text_color(colors.soft)
                    .child(note.to_string()),
            );
        }
        help
    }

    /// The AI's row. The view shows it under the group head; the picture tool stacks rows of
    /// several views to show every state.
    pub fn row(&self, cx: &mut Context<Self>) -> Div {
        let colors = cx.theme().colors;
        let base = || {
            div()
                .flex_none()
                .flex()
                .items_start()
                .gap(px(12.0))
                .min_h(px(68.0))
                .py(px(14.0))
                .px(px(26.0))
                .border_b_1()
                .border_color(colors.line)
        };

        if !self.values.connected {
            return base().child(
                div()
                    .pl(px(24.0))
                    .text_body()
                    .text_color(colors.soft)
                    .child("Blank is not connected to its workspace, so it cannot check your AI."),
            );
        }

        let Some(ai) = &self.values.ai else {
            return base()
                .child(
                    div()
                        .flex_none()
                        .self_start()
                        .mt(px(4.0))
                        .child(WorkingRing::new(WorkingRingSize::Small)),
                )
                .child(
                    div()
                        .text_body()
                        .text_color(colors.soft)
                        .child("Checking your AI."),
                );
        };

        let name = ai.name.as_str();
        let known_version = ai.version.as_deref().filter(|version| !version.is_empty());
        let (kind, version, line, line_colour, help, button): (
            RowMark,
            Option<&str>,
            String,
            Hsla,
            Option<Div>,
            Option<Button>,
        ) = match self.values.setup {
            Some(SetupStep::Installing) => (
                RowMark::Working,
                known_version,
                format!("Installing {name}."),
                colors.ink,
                Some(self.help("This can take a few minutes.", None, None, cx)),
                Some(self.cancel(cx)),
            ),
            Some(SetupStep::SigningIn) => (
                RowMark::Working,
                known_version,
                "Waiting for you to sign in.".to_string(),
                colors.ink,
                Some(self.help(
                    &format!(
                        "Your browser has opened the sign-in page for {name}. Sign in there, then come back to this window."
                    ),
                    None,
                    Some("Blank never sees your password."),
                    cx,
                )),
                Some(self.cancel(cx)),
            ),
            None => match ai.state {
                AiState::Ready => (
                    RowMark::Still(MarkKind::Check),
                    known_version,
                    state_line(name, AiState::Ready),
                    colors.ink,
                    None,
                    Some(self.check_again(true, cx)),
                ),
                AiState::NotSignedIn => {
                    let sign_in = ai.sign_in.as_deref().filter(|line| !line.trim().is_empty());
                    if self.values.can_sign_in {
                        let sign_in_failure = self
                            .values
                            .failure
                            .filter(|failure| failure.step == SetupStep::SigningIn);
                        if let Some(failure) = sign_in_failure {
                            let line =
                                failure_line(name, SetupStep::SigningIn, failure.reason);
                            let help = match sign_in {
                                Some(sign_in) => self.help(
                                    "Try again. If it keeps happening, open the Terminal app, type the line below and press Return.",
                                    Some(sign_in),
                                    None,
                                    cx,
                                ),
                                None => {
                                    self.help("Try again in a moment.", None, None, cx)
                                }
                            };
                            (
                                RowMark::Still(MarkKind::Look),
                                known_version,
                                line,
                                colors.bad,
                                Some(help),
                                Some(self.set_up("Sign in", cx)),
                            )
                        } else {
                            let help = self.help(
                                &format!(
                                    "Blank opens the sign-in page for {name} in your browser. Sign in there to connect it."
                                ),
                                None,
                                Some("Blank never sees your password."),
                                cx,
                            );
                            (
                                RowMark::Still(MarkKind::Look),
                                known_version,
                                state_line(name, AiState::NotSignedIn),
                                colors.bad,
                                Some(help),
                                Some(self.set_up("Sign in", cx)),
                            )
                        }
                    } else {
                        let help = match sign_in {
                            Some(line) => self.help(
                                "Open the Terminal app, type the line below and press Return. Then follow what it says.",
                                Some(line),
                                Some("Blank checks again when you come back to this window."),
                                cx,
                            ),
                            None => self.help(
                                &format!("Sign in to {name} on this computer."),
                                None,
                                Some("Blank checks again when you come back to this window."),
                                cx,
                            ),
                        };
                        (
                            RowMark::Still(MarkKind::Look),
                            known_version,
                            state_line(name, AiState::NotSignedIn),
                            colors.ink,
                            Some(help),
                            Some(self.check_again(false, cx)),
                        )
                    }
                }
                AiState::NotInstalled => {
                    if self.values.can_install {
                        let install_failure = self
                            .values
                            .failure
                            .filter(|failure| failure.step == SetupStep::Installing);
                        if let Some(failure) = install_failure {
                            let line =
                                failure_line(name, SetupStep::Installing, failure.reason);
                            let help = self.help(
                                "Check your internet connection and try again.",
                                None,
                                None,
                                cx,
                            );
                            (
                                RowMark::Still(MarkKind::Look),
                                None,
                                line,
                                colors.bad,
                                Some(help),
                                Some(self.set_up("Set up", cx)),
                            )
                        } else {
                            let help = self.help(
                                &format!(
                                    "Blank can install {name} for you. Then your browser opens so you can sign in."
                                ),
                                None,
                                None,
                                cx,
                            );
                            (
                                RowMark::Still(MarkKind::Look),
                                None,
                                state_line(name, AiState::NotInstalled),
                                colors.ink,
                                Some(help),
                                Some(self.set_up("Set up", cx)),
                            )
                        }
                    } else {
                        let address = setup_address(ai.setup_url.as_deref());
                        let (help, button) = match address {
                            Some(address) => (
                                self.help(
                                    &format!(
                                        "{name} is a program that runs in the terminal. Its setup page shows how to install it."
                                    ),
                                    None,
                                    Some("Blank checks again when you come back to this window."),
                                    cx,
                                ),
                                self.open_setup_page(address, cx),
                            ),
                            None => (
                                self.help(
                                    &format!("Install {name} on this computer."),
                                    None,
                                    Some("Blank checks again when you come back to this window."),
                                    cx,
                                ),
                                self.check_again(false, cx),
                            ),
                        };
                        (
                            RowMark::Still(MarkKind::Look),
                            None,
                            state_line(name, AiState::NotInstalled),
                            colors.ink,
                            Some(help),
                            Some(button),
                        )
                    }
                }
                AiState::Unknown => (
                    RowMark::Still(MarkKind::Look),
                    known_version,
                    state_line(name, AiState::Unknown),
                    colors.bad,
                    None,
                    Some(self.check_again(false, cx)),
                ),
            },
        };

        let mut line1 = div()
            .flex()
            .items_baseline()
            .gap(px(8.0))
            .overflow_hidden()
            .child(
                div()
                    .flex_none()
                    .whitespace_nowrap()
                    .text_strong()
                    .text_color(colors.ink)
                    .child(ai.name.clone()),
            );
        if let Some(version) = version {
            line1 = line1.child(
                div()
                    .min_w_0()
                    .truncate()
                    .text_meta()
                    .text_color(colors.soft)
                    .child(format!("Version {version}")),
            );
        }

        let mut text = div()
            .flex()
            .flex_col()
            .flex_1()
            .min_w_0()
            .child(line1)
            .child(div().text_body().text_color(line_colour).child(line));
        if let Some(help) = help {
            text = text.child(help);
        }

        let mark = match kind {
            RowMark::Still(kind) => Mark::new(kind).into_any_element(),
            RowMark::Working => WorkingRing::new(WorkingRingSize::Small).into_any_element(),
        };
        let mut row = base()
            .child(div().flex_none().self_start().mt(px(4.0)).child(mark))
            .child(text);
        if let Some(button) = button {
            row = row.child(
                div()
                    .flex()
                    .flex_none()
                    .items_center()
                    .justify_end()
                    .min_w(px(104.0))
                    .self_start()
                    .mt(px(4.0))
                    .child(button),
            );
        }
        row
    }

    /// Handles keys while the Settings view itself holds the keyboard. Tab moves to the first
    /// choice on the screen, and Space and Enter change nothing.
    fn key_down(
        &mut self,
        event: &gpui::KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let key = event.keystroke.key.as_str();
        if key == "tab" {
            cx.stop_propagation();
            if event.keystroke.modifiers.shift {
                window.focus_prev(cx);
            } else {
                window.focus_next(cx);
            }
        } else if key == "enter"
            || key == "space"
            || event.keystroke.key_char.as_deref() == Some(" ")
        {
            cx.stop_propagation();
        }
    }
}

impl Render for SettingsView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let colors = cx.theme().colors;
        self.ensure_handles(cx);
        if !self.focus_placed {
            self.focus_placed = true;
            window.focus(&self.focus_handle, cx);
        }

        let back = div().flex().flex_none().pt(px(16.0)).px(px(26.0)).child(
            BackLink::new("settings-back", self.back.clone())
                .on_click(cx.listener(|_, _, _, cx| cx.emit(SettingsEvent::Back))),
        );
        let head = div()
            .flex()
            .flex_col()
            .flex_none()
            .pt(px(6.0))
            .px(px(26.0))
            .pb(px(16.0))
            .child(
                div()
                    .text_title()
                    .text_color(colors.ink)
                    .truncate()
                    .child("Settings"),
            );
        let model_row = self
            .choices
            .as_ref()
            .is_some_and(|choices| !choices.models.is_empty())
            .then(|| self.model_row(cx));
        let effort_row = self
            .choices
            .as_ref()
            .is_some_and(|choices| !choices.efforts.is_empty())
            .then(|| self.effort_row(window, cx));
        let your_ai_heading = self.part_heading("Your AI", cx);
        let mut body = div()
            .id("settings-body")
            .flex()
            .flex_col()
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .track_scroll(&self.scroll)
            .child(your_ai_heading)
            .child(self.row(cx));
        if let Some(row) = model_row {
            body = body.child(row);
        }
        if let Some(row) = effort_row {
            body = body.child(row);
        }
        let look_heading = self.part_heading("Look", cx);
        let look_row = self.look_row(window, cx);
        let about_heading = self.part_heading("About", cx);
        let about_row = self.about_row(cx);
        let account_heading = if self.values.account.is_some() {
            Some(self.part_heading("Account", cx))
        } else {
            None
        };
        let account_row = self.account_section(cx);
        body = body
            .child(look_heading)
            .child(look_row)
            .child(about_heading)
            .child(about_row);
        if let Some(heading) = account_heading {
            body = body.child(heading).child(account_row);
        }

        div()
            .flex()
            .flex_col()
            .flex_1()
            .min_h_0()
            .track_focus(&self.focus_handle)
            .on_key_down(cx.listener(Self::key_down))
            .child(back)
            .child(head)
            .child(body)
    }
}

#[cfg(test)]
mod tests {
    use super::setup_address;

    #[test]
    fn only_an_https_address_counts_as_one() {
        assert_eq!(
            setup_address(Some("https://code.claude.com/docs/en/setup")),
            Some("https://code.claude.com/docs/en/setup")
        );
        assert_eq!(setup_address(Some("http://example.com/setup")), None);
        assert_eq!(setup_address(Some("code.claude.com")), None);
        assert_eq!(setup_address(Some("")), None);
        assert_eq!(setup_address(None), None);
    }
}
