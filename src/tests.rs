use super::app::layout;
use super::*;
#[test]
#[cfg(windows)]
fn offline_preview_executable_is_matched_by_case_insensitive_basename() {
    use std::path::Path;

    assert!(is_preview_executable(Path::new(
        r"C:\Preview files\SHELLWIZ-preview.EXE"
    )));
    assert!(!is_preview_executable(Path::new(
        r"C:\ShellWiz-Preview.exe\ShellWiz.exe"
    )));
    assert!(!is_preview_executable(Path::new(
        "ShellWiz-Preview.exe.old"
    )));
}

#[test]
fn preview_windows_leave_global_start_shortcuts_alone() {
    for mode in [Mode::Preview, Mode::Secondary, Mode::Backdrop(1, 2)] {
        assert!(!mode.binds_host_shortcuts(false));
        assert!(!mode.binds_host_shortcuts(true));
    }
    for mode in [Mode::Current, Mode::Bar, Mode::Shell, Mode::Keys] {
        assert!(mode.binds_host_shortcuts(false));
        assert!(!mode.binds_host_shortcuts(true));
    }
}

#[test]
#[cfg(windows)]
fn only_a_live_shared_taskbar_owns_the_windows_key() {
    assert!(Mode::Current.handles_win(false, false, false));
    assert!(!Mode::Current.handles_win(true, false, false));
    assert!(!Mode::Current.handles_win(false, true, false));
    assert!(!Mode::Current.handles_win(false, false, true));
    for mode in [
        Mode::Secondary,
        Mode::Keys,
        Mode::Preview,
        Mode::Shell,
        Mode::Bar,
        Mode::Backdrop(1, 2),
    ] {
        assert!(!mode.handles_win(false, false, false));
    }
}
#[test]
fn panels_fit_above_bar() {
    for (w, h) in [(640., 510.), (820., 615.), (2560., 1440.), (3840., 2160.)] {
        let r = Rect::from_min_size(pos2(0., 0.), vec2(w, h));
        for p in [
            Panel::Start,
            Panel::Settings,
            Panel::Confirm,
            Panel::Quick,
            Panel::Network,
            Panel::Mixer,
            Panel::TrayApps,
            Panel::Calendar,
            Panel::Shortcuts,
            Panel::Notifications,
        ] {
            let dock = bar_edge::Dock::default();
            let bar = dock.bar(r, 0.0);
            let popup = layout(r, bar, dock, p, false);
            let aligned = layout(r, bar, dock, p, true);
            assert!(r.contains_rect(aligned));
            if p == Panel::Start {
                assert_eq!(aligned.left(), 12.);
            }
            assert!(r.contains_rect(popup) && r.contains_rect(bar));
            assert!(bar.top() - popup.bottom() >= 9.9);
        }
    }
}
