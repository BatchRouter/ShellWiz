//! A row that is no app, page or window, and how it looks.
use super::super::*;
use super::content::Offer;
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
    /// Searches inside files for these words.
    Inside(String),
    /// Lists file names, which nothing does without this choice.
    Index(Offer),
    /// Never offers that again.
    NotNow,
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
    /// Bytes of `detail` that are marked.
    pub marks: Vec<std::ops::Range<usize>>,
    /// Written quietly: it only says what is not there.
    pub muted: bool,
}

impl Extra {
    pub fn new(icon: Icon, title: impl Into<String>, detail: impl Into<String>, does: Do) -> Self {
        Self {
            icon,
            title: title.into(),
            detail: detail.into(),
            does,
            needs_pick: false,
            marks: Vec::new(),
            muted: false,
        }
    }

    /// A sentence in the list. It does not take the mark by itself.
    pub fn note(icon: Icon, title: impl Into<String>, detail: impl Into<String>) -> Self {
        Self::new(icon, title, detail, Do::Nothing).picked()
    }

    pub fn muted(mut self) -> Self {
        self.muted = true;
        self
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
    row_background(painter, rect, &response, selected, false);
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
        if extra.muted {
            colors().muted
        } else {
            colors().text
        },
        Align::Min,
    );
    if !extra.marks.is_empty() {
        let place = at(rect.left() + 43.0, rect.top() + 24.0, width, 14.0);
        marked_text(painter, place, &extra.detail, &extra.marks);
    } else if !one {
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

/// One row of text with the found words on a ground of the accent color.
fn marked_text(painter: &Painter, rect: Rect, text: &str, marks: &[std::ops::Range<usize>]) {
    let font = fonts::font(painter.ctx(), 10.5, fonts::REGULAR);
    let plain = egui::TextFormat::simple(font.clone(), colors().muted);
    let mut found = egui::TextFormat::simple(font, colors().text);
    found.background = colors().accent.gamma_multiply(0.35);
    let mut job = egui::text::LayoutJob::default();
    let mut shown = 0;
    for mark in marks {
        if mark.start < shown {
            continue;
        }
        let (Some(before), Some(word)) = (text.get(shown..mark.start), text.get(mark.clone()))
        else {
            continue;
        };
        job.append(before, 0.0, plain.clone());
        job.append(word, 0.0, found.clone());
        shown = mark.end;
    }
    job.append(text.get(shown..).unwrap_or_default(), 0.0, plain);
    job.wrap.max_width = rect.width();
    job.wrap.max_rows = 1;
    job.wrap.break_anywhere = true;
    let galley = painter.layout_job(job);
    let origin = pos2(rect.left(), rect.center().y - galley.size().y * 0.5);
    painter
        .with_clip_rect(rect)
        .galley(origin, galley, colors().muted);
}
