//! Semantic design tokens and Light/Dark theme state for `blank`.

use std::{fs, io, path::Path};

use gpui::{App, Global, Hsla, WindowAppearance, rgb, rgba};

/// The name of the file in the workspace's state folder that keeps the look of the window.
pub const LOOK_FILE: &str = "look";

/// Active visual theme mode.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ThemeMode {
    Light,
    Dark,
}

impl ThemeMode {
    /// The look as the plain word kept in the look file.
    pub fn word(self) -> &'static str {
        match self {
            ThemeMode::Light => "light",
            ThemeMode::Dark => "dark",
        }
    }

    /// The look a plain word names, when it names one this version knows.
    pub fn from_word(word: &str) -> Option<ThemeMode> {
        match word.trim() {
            "light" => Some(ThemeMode::Light),
            "dark" => Some(ThemeMode::Dark),
            _ => None,
        }
    }

    /// The native window appearance that matches this look.
    fn appearance(self) -> WindowAppearance {
        match self {
            ThemeMode::Light => WindowAppearance::Light,
            ThemeMode::Dark => WindowAppearance::Dark,
        }
    }
}

/// Reads the look kept in `folder`. With no file, an empty file, or a word this version
/// does not know, the look is light.
pub fn read_look(folder: &Path) -> ThemeMode {
    let Ok(text) = fs::read_to_string(folder.join(LOOK_FILE)) else {
        return ThemeMode::Light;
    };
    ThemeMode::from_word(&text).unwrap_or(ThemeMode::Light)
}

/// Keeps `mode` as the look in `folder`. Makes the folder when it is not there yet.
pub fn write_look(folder: &Path, mode: ThemeMode) -> io::Result<()> {
    fs::create_dir_all(folder)?;
    fs::write(folder.join(LOOK_FILE), format!("{}\n", mode.word()))
}

/// Semantic color tokens used across all `blank` UI surfaces and components.
#[derive(Clone, Copy, Debug)]
pub struct ThemeColors {
    /// Window background. On its way out; use `bg`.
    pub window: Hsla,
    /// Hovered or opened row, input field. On its way out; use `hover`.
    pub raised: Hsla,
    /// Pressed or selected row, disabled button. On its way out; use `fill`.
    pub pressed: Hsla,
    /// 1 px lines between rows. On its way out; use `line`.
    pub hairline: Hsla,
    /// Stronger line: quote bar, key outline. On its way out; use `edge`.
    pub hairline_strong: Hsla,
    /// Main text.
    pub ink: Hsla,
    /// The button under the pointer. On its way out; use `now`.
    pub ink_hover: Hsla,
    /// Secondary text, the button while pressed. On its way out; use `soft_on`.
    pub ink_2: Hsla,
    /// Quiet text: labels, meta, column names. On its way out; use `soft`.
    pub ink_3: Hsla,
    /// Disabled text only. On its way out; use `off`.
    pub ink_4: Hsla,
    /// Anything the AI prepared that nobody has approved yet. On its way out; use `wait`.
    pub pencil: Hsla,
    /// Dashed line under an AI-prepared value. On its way out; use `wait_line`.
    pub pencil_line: Hsla,
    /// Background behind an AI-prepared summary line. On its way out; use `wait_fill`.
    pub pencil_wash: Hsla,
    /// The approved mark. On its way out; use `status_ok`.
    pub emerald: Hsla,
    /// Needs a look. On its way out; use `status_sent`.
    pub amber: Hsla,
    /// Failed. On its way out; use `bad`.
    pub red: Hsla,
    /// First chart series colour. On its way out; use `now`.
    pub chart_1: Hsla,
    /// Second chart series colour. On its way out; use `then`.
    pub chart_2: Hsla,
    /// Third chart series colour. On its way out; use `mid`.
    pub chart_3: Hsla,
    /// Fourth chart series colour. On its way out; use `past`.
    pub chart_4: Hsla,
    /// Fifth chart series colour. On its way out; use `wait_mark`.
    pub chart_5: Hsla,
    /// Sixth chart series colour. On its way out; use `wait_line`.
    pub chart_6: Hsla,
    /// The window.
    pub bg: Hsla,
    /// Things that float: menus, toasts, tooltips.
    pub raise: Hsla,
    /// Inside a text field, a pick list, a tick box.
    pub field: Hsla,
    /// A card on a board.
    pub tile: Hsla,
    /// A plain button at rest.
    pub btn: Hsla,
    /// Plain button under the pointer.
    pub btn_over: Hsla,
    /// Plain button pressed.
    pub btn_down: Hsla,
    /// A row under the pointer.
    pub hover: Hsla,
    /// The new-row form, the bar over ticked rows.
    pub band: Hsla,
    /// A closed day in a calendar.
    pub shut: Hsla,
    /// A settled block (a job in a calendar), a quiet button under the pointer.
    pub fill: Hsla,
    /// The grey bars shown while something opens.
    pub bone: Hsla,
    /// Thin lines between rows and areas.
    pub line: Hsla,
    /// The line around buttons, fields, menus; the line under column names.
    pub edge: Hsla,
    /// The line around a tick box, dashed drop area.
    pub mark: Hsla,
    /// A card's line under the pointer.
    pub edge_over: Hsla,
    /// The shadow under floating things.
    pub shade: Hsla,
    /// Quiet text: labels, column names, second lines.
    pub soft: Hsla,
    /// Quiet text on a `fill` block.
    pub soft_on: Hsla,
    /// Placeholder text in a field.
    pub hint: Hsla,
    /// Text on `now` or `ink` blocks.
    pub on: Hsla,
    /// Text of a switched-off control.
    pub off: Hsla,
    /// Line of a switched-off plain button.
    pub off_line: Hsla,
    /// Fill of a switched-off main button.
    pub off_fill: Hsla,
    /// Text of a switched-off main button.
    pub off_ink: Hsla,
    /// The main button, a ticked box, a switch that is on, the chosen day, the send arrow.
    pub main: Hsla,
    /// Text and icons on `main`.
    pub on_main: Hsla,
    /// Main button under the pointer.
    pub over: Hsla,
    /// Main button pressed.
    pub down: Hsla,
    /// The selected row, the chosen segment, a menu row under the pointer.
    pub pick: Hsla,
    /// Line between ticked rows.
    pub pick_line: Hsla,
    /// Line of the field or button that holds the keyboard.
    pub focus: Hsla,
    /// 3 px ring around the field that holds the keyboard.
    pub halo: Hsla,
    /// Text of anything that waits for the owner's yes.
    pub wait: Hsla,
    /// Line around a waiting block, underline of quoted proof.
    pub wait_line: Hsla,
    /// Fill of a waiting block.
    pub wait_fill: Hsla,
    /// A waiting bar or square in a graph or toast.
    pub wait_mark: Hsla,
    /// Problem text, Delete.
    pub bad: Hsla,
    /// Delete under the pointer.
    pub bad_fill: Hsla,
    /// Delete pressed.
    pub bad_down: Hsla,
    /// Line of Delete under the pointer.
    pub bad_line: Hsla,
    /// Status square, neutral.
    pub status_new: Hsla,
    /// Status square, under way.
    pub status_talk: Hsla,
    /// Status square, needs attention.
    pub status_sent: Hsla,
    /// Status square, good.
    pub status_ok: Hsla,
    /// Status square, bad.
    pub status_late: Hsla,
    /// Graph: this period or first series; the today mark.
    pub now: Hsla,
    /// Graph: comparison or second series.
    pub then: Hsla,
    /// Graph: earlier periods.
    pub past: Hsla,
    /// Graph: middle share.
    pub mid: Hsla,
    /// Text on `mid`.
    pub on_mid: Hsla,
    /// A switch that is off.
    pub slot: Hsla,
    /// The knob of a switch.
    pub knob: Hsla,
    /// A tooltip or key hint block.
    pub tag: Hsla,
    /// The key inside a key hint.
    pub key: Hsla,
}

impl ThemeColors {
    /// Dark theme semantic palette.
    pub fn dark() -> Self {
        Self {
            window: rgb(0x19212b).into(),
            raised: rgb(0x222a33).into(),
            pressed: rgb(0x2e353e).into(),
            hairline: rgb(0x303740).into(),
            hairline_strong: rgb(0x474d55).into(),
            ink: rgb(0xe6e8eb).into(),
            ink_hover: rgb(0xb9bfc7).into(),
            ink_2: rgb(0xaab0b8).into(),
            ink_3: rgb(0xa0a6ae).into(),
            ink_4: rgb(0x676c73).into(),
            pencil: rgb(0x8fb9e8).into(),
            pencil_line: rgb(0x3a5473).into(),
            pencil_wash: rgb(0x222f3f).into(),
            emerald: rgb(0x3fb374).into(),
            amber: rgb(0xe3a233).into(),
            red: rgb(0xf2938a).into(),
            chart_1: rgb(0xb9bfc7).into(),
            chart_2: rgb(0x666d76).into(),
            chart_3: rgb(0x858c95).into(),
            chart_4: rgb(0x495058).into(),
            chart_5: rgb(0x6c9acd).into(),
            chart_6: rgb(0x3a5473).into(),
            bg: rgb(0x19212b).into(),
            raise: rgb(0x272e38).into(),
            field: rgb(0x202831).into(),
            tile: rgb(0x222a33).into(),
            btn: rgb(0x29313a).into(),
            btn_over: rgb(0x353c44).into(),
            btn_down: rgb(0x202831).into(),
            hover: rgb(0x222a33).into(),
            band: rgb(0x242c36).into(),
            shut: rgb(0x141a22).into(),
            fill: rgb(0x2e353e).into(),
            bone: rgb(0x2e353e).into(),
            line: rgb(0x303740).into(),
            edge: rgb(0x474d55).into(),
            mark: rgb(0x70757c).into(),
            edge_over: rgb(0x70757c).into(),
            shade: rgba(0x0000006b).into(),
            soft: rgb(0xa0a6ae).into(),
            soft_on: rgb(0xaab0b8).into(),
            hint: rgb(0x949aa3).into(),
            on: rgb(0x1b1d20).into(),
            off: rgb(0x676c73).into(),
            off_line: rgb(0x323942).into(),
            off_fill: rgb(0x2b333c).into(),
            off_ink: rgb(0x757a80).into(),
            main: rgb(0x4371a6).into(),
            on_main: rgb(0xffffff).into(),
            over: rgb(0x4978ae).into(),
            down: rgb(0x38618f).into(),
            pick: rgb(0x29394d).into(),
            pick_line: rgb(0x334a65).into(),
            focus: rgb(0x7ba3d3).into(),
            halo: rgba(0x6ba1e03d).into(),
            wait: rgb(0x8fb9e8).into(),
            wait_line: rgb(0x3a5473).into(),
            wait_fill: rgb(0x222f3f).into(),
            wait_mark: rgb(0x6c9acd).into(),
            bad: rgb(0xf2938a).into(),
            bad_fill: rgb(0x312e35).into(),
            bad_down: rgb(0x44383e).into(),
            bad_line: rgb(0x704f51).into(),
            status_new: rgb(0x7f868f).into(),
            status_talk: rgb(0xccd1d7).into(),
            status_sent: rgb(0xe3a233).into(),
            status_ok: rgb(0x3fb374).into(),
            status_late: rgb(0xe8685c).into(),
            now: rgb(0xb9bfc7).into(),
            then: rgb(0x666d76).into(),
            past: rgb(0x495058).into(),
            mid: rgb(0x858c95).into(),
            on_mid: rgb(0x16181b).into(),
            slot: rgb(0x575d64).into(),
            knob: rgb(0xeceef0).into(),
            tag: rgb(0x474d55).into(),
            key: rgb(0x676c73).into(),
        }
    }

    /// Light theme semantic palette.
    pub fn light() -> Self {
        Self {
            window: rgb(0xfafbfc).into(),
            raised: rgb(0xf3f5f8).into(),
            pressed: rgb(0xebeff3).into(),
            hairline: rgb(0xe1e5ea).into(),
            hairline_strong: rgb(0xcad0d8).into(),
            ink: rgb(0x222a34).into(),
            ink_hover: rgb(0x2c3541).into(),
            ink_2: rgb(0x55606d).into(),
            ink_3: rgb(0x5c6674).into(),
            ink_4: rgb(0xa2aab4).into(),
            pencil: rgb(0x2e6199).into(),
            pencil_line: rgb(0xb7cbe2).into(),
            pencil_wash: rgb(0xeef4fa).into(),
            emerald: rgb(0x1d9753).into(),
            amber: rgb(0xdc8e00).into(),
            red: rgb(0xb5291d).into(),
            chart_1: rgb(0x2c3541).into(),
            chart_2: rgb(0xa0a8b2).into(),
            chart_3: rgb(0x677181).into(),
            chart_4: rgb(0xcdd3da).into(),
            chart_5: rgb(0x83a9d4).into(),
            chart_6: rgb(0xb7cbe2).into(),
            bg: rgb(0xfafbfc).into(),
            raise: rgb(0xfefeff).into(),
            field: rgb(0xfefeff).into(),
            tile: rgb(0xfefeff).into(),
            btn: rgb(0xfefeff).into(),
            btn_over: rgb(0xf1f4f7).into(),
            btn_down: rgb(0xe1e6ec).into(),
            hover: rgb(0xf3f5f8).into(),
            band: rgb(0xf2f5f8).into(),
            shut: rgb(0xf3f5f8).into(),
            fill: rgb(0xebeff3).into(),
            bone: rgb(0xe9edf1).into(),
            line: rgb(0xe1e5ea).into(),
            edge: rgb(0xcad0d8).into(),
            mark: rgb(0xacb4be).into(),
            edge_over: rgb(0x929ba6).into(),
            shade: rgba(0x1e2a3a1f).into(),
            soft: rgb(0x5c6674).into(),
            soft_on: rgb(0x55606d).into(),
            hint: rgb(0x646e7b).into(),
            on: rgb(0xf8fafb).into(),
            off: rgb(0xa2aab4).into(),
            off_line: rgb(0xe5e9ee).into(),
            off_fill: rgb(0xebeff3).into(),
            off_ink: rgb(0x8e97a2).into(),
            main: rgb(0x4674a9).into(),
            on_main: rgb(0xffffff).into(),
            over: rgb(0x3b6595).into(),
            down: rgb(0x30557f).into(),
            pick: rgb(0xe3ebf5).into(),
            pick_line: rgb(0xcfdbea).into(),
            focus: rgb(0x6590c2).into(),
            halo: rgba(0x4674a92e).into(),
            wait: rgb(0x2e6199).into(),
            wait_line: rgb(0xb7cbe2).into(),
            wait_fill: rgb(0xeef4fa).into(),
            wait_mark: rgb(0x83a9d4).into(),
            bad: rgb(0xb5291d).into(),
            bad_fill: rgb(0xfbefee).into(),
            bad_down: rgb(0xf6dcda).into(),
            bad_line: rgb(0xe2b0ab).into(),
            status_new: rgb(0x9aa2ac).into(),
            status_talk: rgb(0x4b5461).into(),
            status_sent: rgb(0xdc8e00).into(),
            status_ok: rgb(0x1d9753).into(),
            status_late: rgb(0xcf3428).into(),
            now: rgb(0x2c3541).into(),
            then: rgb(0xa0a8b2).into(),
            past: rgb(0xcdd3da).into(),
            mid: rgb(0x677181).into(),
            on_mid: rgb(0xffffff).into(),
            slot: rgb(0xbac1ca).into(),
            knob: rgb(0xffffff).into(),
            tag: rgb(0x2b3440).into(),
            key: rgb(0x4f5967).into(),
        }
    }

    /// Returns the palette matching `mode`.
    pub fn for_mode(mode: ThemeMode) -> Self {
        match mode {
            ThemeMode::Light => Self::light(),
            ThemeMode::Dark => Self::dark(),
        }
    }
}

/// Global GPUI theme state.
#[derive(Clone, Debug)]
pub struct Theme {
    pub mode: ThemeMode,
    pub colors: ThemeColors,
}

impl Global for Theme {}

impl Theme {
    /// Creates a theme for the given mode.
    pub fn for_mode(mode: ThemeMode) -> Self {
        Self {
            mode,
            colors: ThemeColors::for_mode(mode),
        }
    }

    /// Creates a dark theme.
    pub fn dark() -> Self {
        Self::for_mode(ThemeMode::Dark)
    }

    /// Creates a light theme.
    pub fn light() -> Self {
        Self::for_mode(ThemeMode::Light)
    }

    /// Initializes the global theme for `mode` and the native window chrome that matches it.
    pub fn init(cx: &mut App, mode: ThemeMode) {
        Self::set_mode(cx, mode);
    }

    /// Switches every window between light and dark, with the native window chrome and title
    /// bar that match, and redraws them all.
    pub fn set_mode(cx: &mut App, mode: ThemeMode) {
        cx.set_global(Self::for_mode(mode));
        cx.set_window_appearance(Some(mode.appearance()));
        cx.refresh_windows();
    }
}

/// Extension trait for reading the active [`Theme`] from GPUI's [`App`].
pub trait ActiveTheme {
    fn theme(&self) -> &Theme;
}

impl ActiveTheme for App {
    fn theme(&self) -> &Theme {
        self.global::<Theme>()
    }
}

#[cfg(test)]
mod tests {
    use std::time::{SystemTime, UNIX_EPOCH};

    use super::*;

    #[test]
    fn the_look_file_is_read_leniently() {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|duration| duration.as_nanos())
            .unwrap_or(0);
        let root =
            std::env::temp_dir().join(format!("blank_theme_look_{}_{nanos}", std::process::id()));
        let no_file = root.join("no-file");
        assert_eq!(read_look(&no_file), ThemeMode::Light);

        let empty = root.join("empty");
        fs::create_dir_all(&empty).unwrap();
        fs::write(empty.join(LOOK_FILE), "").unwrap();
        assert_eq!(read_look(&empty), ThemeMode::Light);

        let wrong = root.join("wrong");
        fs::create_dir_all(&wrong).unwrap();
        fs::write(wrong.join(LOOK_FILE), "purple\n").unwrap();
        assert_eq!(read_look(&wrong), ThemeMode::Light);

        let dark = root.join("dark");
        write_look(&dark, ThemeMode::Dark).unwrap();
        assert_eq!(read_look(&dark), ThemeMode::Dark);

        let light = root.join("light");
        write_look(&light, ThemeMode::Light).unwrap();
        assert_eq!(read_look(&light), ThemeMode::Light);

        let _ = fs::remove_dir_all(&root);
    }
}
