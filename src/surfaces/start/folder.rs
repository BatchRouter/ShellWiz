//! The open folder: its name on top and a frame around its apps.
use super::*;
use crate::model::folders::{self, FolderEdit};
use search::FolderTile;

/// Around the name and the tiles. Letting an app go outside takes it out.
pub(super) fn frame(left: f32, top: f32, width: f32, apps: usize) -> Rect {
    // As `draw_group` lays the tiles out.
    let columns = ((width - 10.0 + 7.0) / 78.0).clamp(1.0, 6.0) as usize;
    let rows = apps.div_ceil(columns) as f32;
    Rect::from_min_max(
        pos2(left - 8.0, top + 71.0),
        pos2(left + width - 2.0, top + 115.0 + rows * 89.0 + 4.0),
    )
}

/// Takes the app out that was let go outside the folder.
pub(super) fn taken_out(ctx: &egui::Context, frame: Rect) {
    let released = ctx.input(|input| {
        let gone = input.pointer.primary_released();
        input.pointer.interact_pos().filter(|_| gone)
    });
    if released.is_some_and(|pointer| !frame.contains(pointer))
        && let Some(held) = egui::DragAndDrop::take_payload::<pins::PinDrag>(ctx)
    {
        folders::ask(ctx, FolderEdit::TakeOut(held.path.clone()));
    }
}

impl Surfaces {
    pub(super) fn folder_header(
        &mut self,
        ui: &mut Ui,
        row: Rect,
        frame: Rect,
        folder: &FolderTile,
    ) {
        panel(ui.painter(), frame, 12.0, colors().surface, colors().line);
        let back = at(row.left(), row.top(), 30.0, row.height());
        let label = "Back to pinned apps";
        if icon_control(ui, back, "folder_back", label, Icon::Back, colors().accent).clicked() {
            self.folder = None;
            self.selected = None;
            self.focus_search = true;
            ui.ctx().request_repaint();
        }
        let field = Rect::from_min_max(
            pos2(back.right() + 6.0, row.top()),
            pos2(row.right() - 16.0, row.bottom()),
        );
        let mut name = folder.name.clone();
        let font = fonts::font(ui.ctx(), 15.0, fonts::HEADING);
        let response = ui.place(
            field,
            egui::TextEdit::singleline(&mut name)
                .id(ui.make_persistent_id("folder_name"))
                .font(font)
                .char_limit(40)
                .text_color(colors().text)
                .hint_text(egui::RichText::new(folders::UNNAMED).color(colors().muted))
                .vertical_align(Align::Center)
                .desired_width(field.width())
                .min_size(field.size()),
        );
        response.widget_info(|| {
            egui::WidgetInfo::labeled(egui::WidgetType::TextEdit, true, "Name of the folder")
        });
        if response.changed() {
            let member = folder.apps[0].path.clone();
            folders::ask(ui.ctx(), FolderEdit::Rename { member, name });
        }
        if response.lost_focus() && ui.input(|input| input.key_pressed(Key::Enter)) {
            self.focus_search = true;
            ui.ctx().request_repaint();
        }
    }
}
