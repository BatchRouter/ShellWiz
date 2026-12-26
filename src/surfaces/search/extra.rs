//! A row that is no app, page or window, and how it looks.
use super::super::*;
use super::programs::Program;
use super::state::Shows;

/// What a row does when it is chosen.
#[derive(Clone)]
pub(in crate::surfaces) enum Do {
    Nothing,
    Back,
    /// Shows other rows in place of these.
    Show(Shows),
    Open(Entry),
    /// Takes an entry off the list of recent ones.
    Forget(std::path::PathBuf),
    Rule(crate::learned::rules::Change),
    Folder(crate::model::folders::FolderEdit),
    Action(Action),
    Start {
        line: Vec<String>,
        terminal: bool,
    },
    Dark(bool),
    /// So many minutes.
    #[cfg(target_os = "linux")]
    Timer(u32),
    EmptyTrash,
    End {
        program: Program,
        force: bool,
    },
}

#[derive(Clone)]
pub(in crate::surfaces) struct Extra {
    pub icon: Icon,
    pub title: String,
    pub detail: String,
    pub does: Do,
    /// Typing and Enter are not enough.
    pub needs_pick: bool,
}

impl Extra {
    pub fn new(icon: Icon, title: impl Into<String>, detail: impl Into<String>, does: Do) -> Self {
        Self {
            icon,
            title: title.into(),
            detail: detail.into(),
            does,
            needs_pick: false,
        }
    }

    /// A sentence in the list. It does not take the mark by itself.
    pub fn note(icon: Icon, title: impl Into<String>, detail: impl Into<String>) -> Self {
        Self::new(icon, title, detail, Do::Nothing).picked()
    }

    pub fn picked(mut self) -> Self {
        self.needs_pick = true;
        self
    }
}

pub(in crate::surfaces) fn extra_button(
    ui: &Ui,
    rect: Rect,
    extra: &Extra,
    selected: bool,
) -> bool {
    let id = ("extra", &extra.title, &extra.detail);
    let response = control(ui, rect, id, &extra.title);
    let painter = ui.painter();
    row_background(painter, rect, &response, selected, true);
    icon(
        painter,
        pos2(rect.left() + 22.0, rect.center().y),
        20.0,
        extra.icon,
        colors().accent,
    );
    let width = rect.width() - 55.0;
    let one = extra.detail.is_empty();
    clipped_text(
        painter,
        at(
            rect.left() + 43.0,
            rect.top() + if one { 0.0 } else { 5.0 },
            width,
            if one { rect.height() } else { 17.0 },
        ),
        &extra.title,
        13.0,
        fonts::LABEL,
        colors().text,
        Align::Min,
    );
    if !one {
        clipped_text(
            painter,
            at(rect.left() + 43.0, rect.top() + 24.0, width, 14.0),
            &extra.detail,
            10.5,
            fonts::REGULAR,
            colors().muted,
            Align::Min,
        );
    }
    let text = format!("{}\n{}", extra.title, extra.detail);
    response.on_hover_text(text.trim_end()).clicked()
}
