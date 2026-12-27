use super::*;

#[derive(Clone, Copy, PartialEq, Eq, Default, Debug, Hash)]
pub(super) enum Scope {
    #[default]
    All,
    Apps,
    Settings,
    Windows,
    Places,
    Files,
}

impl Scope {
    pub(super) fn includes(self, kind: Self) -> bool {
        self == Self::All || self == kind
    }

    fn label(self) -> &'static str {
        match self {
            Self::All => "All",
            Self::Apps => "Apps",
            Self::Settings => "Settings",
            Self::Windows => "Windows",
            Self::Places => "Places",
            Self::Files => "Files",
        }
    }

    fn options(files: bool) -> &'static [Self] {
        const OPTIONS: &[Scope] = &[
            Scope::All,
            Scope::Apps,
            Scope::Settings,
            Scope::Windows,
            Scope::Places,
            Scope::Files,
        ];
        if files { OPTIONS } else { &OPTIONS[..5] }
    }

    fn step(self, options: &[Self], delta: isize) -> Self {
        let current = options.iter().position(|&item| self == item).unwrap_or(0);
        options[(current as isize + delta).rem_euclid(options.len() as isize) as usize]
    }

    pub(super) fn show(&mut self, ui: &Ui, area: Rect, files: bool) -> bool {
        let options = Self::options(files);
        let before = *self;
        let step = ui.input_mut(|input| {
            if input.consume_key(Modifiers::CTRL | Modifiers::SHIFT, Key::Tab) {
                -1
            } else if input.consume_key(Modifiers::CTRL, Key::Tab) {
                1
            } else {
                0
            }
        });
        *self = self.step(options, step);
        let gap = 4.;
        let available = (area.width() - gap * (options.len() - 1) as f32).max(0.);
        let preferred = |scope: Scope| match scope {
            Scope::All => 46.,
            Scope::Apps => 59.,
            Scope::Settings => 80.,
            Scope::Windows => 84.,
            Scope::Places => 65.,
            Scope::Files => 54.,
        };
        let scale = (available / options.iter().copied().map(preferred).sum::<f32>()).min(1.);
        let mut x = area.left();
        for &scope in options {
            let rect = at(x, area.top(), preferred(scope) * scale, area.height());
            x = rect.right() + gap;
            let response = control(ui, rect, ("search_scope", scope), scope.label());
            if response.clicked() {
                *self = scope;
            }
            let selected = *self == scope;
            let palette = colors();
            if selected || response.hovered() {
                ui.painter().rect_filled(
                    rect,
                    8.,
                    if selected {
                        palette.active
                    } else {
                        palette.hover
                    },
                );
            }
            focus_ring(ui.painter(), rect, &response);
            clipped_text(
                ui.painter(),
                rect,
                scope.label(),
                if scale < 0.9 { 11. } else { 12.5 },
                fonts::LABEL,
                if selected {
                    palette.accent
                } else {
                    palette.text
                },
                Align::Center,
            );
            response.on_hover_text(match scope {
                Scope::All => "Search everything  ·  Ctrl+Tab to switch".to_owned(),
                _ => format!(
                    "Search only {}  ·  Ctrl+Tab to switch",
                    scope.label().to_lowercase()
                ),
            });
        }
        if area.right() - x > 113.0 {
            text(
                ui.painter(),
                area.right_center() - vec2(3., 0.),
                Align2::RIGHT_CENTER,
                "Ctrl+Tab to switch",
                11.0,
                fonts::REGULAR,
                colors().muted,
            );
        }
        *self != before
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scope_order_wraps_and_handles_a_disappearing_file_index() {
        let local = Scope::options(false);
        assert_eq!(Scope::All.step(local, -1), Scope::Places);
        assert_eq!(Scope::Places.step(local, 1), Scope::All);
        assert_eq!(Scope::Files.step(local, 0), Scope::All);
        let all = Scope::options(true);
        assert_eq!(Scope::All.step(all, -1), Scope::Files);
        assert_eq!(Scope::Files.step(all, 1), Scope::All);
    }
}
