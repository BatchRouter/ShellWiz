use std::sync::mpsc::{self, Receiver, Sender};
use std::thread;
use std::time::{Duration, Instant};

use eframe::egui::Context;
use windows_sys::Win32::Graphics::Gdi::DEVMODEW;

use super::Mode;
use super::native::{self, Change, ModeState, Screen, Target};

const PREVIEW_LENGTH: Duration = Duration::from_secs(15);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Decision {
    Keep,
    Revert,
}

pub(super) enum Update {
    Active(Instant),
    Finished(Result<&'static str, String>),
}

enum Outcome {
    Saved,
    Reverted,
    Expired,
}

pub(super) struct Preview {
    pub updates: Receiver<Update>,
    pub decision: Option<Sender<Decision>>,
    pub deadline: Option<Instant>,
}

impl Preview {
    pub fn start(
        desktop: Vec<Screen>,
        target: Target,
        mode: Mode,
        repaint: Context,
    ) -> Result<Self, String> {
        let (decision, decisions) = mpsc::channel();
        let (updates, receiver) = mpsc::channel();
        thread::Builder::new()
            .name("display-preview".into())
            .spawn(move || {
                let report = |update| {
                    let _ = updates.send(update);
                    repaint.request_repaint();
                };
                let result = run_preview(&desktop, &target, mode, &decisions, &report);
                report(Update::Finished(result));
            })
            .map_err(|error| format!("Could not start the display preview. {error}"))?;
        Ok(Self {
            updates: receiver,
            decision: Some(decision),
            deadline: None,
        })
    }
}

fn run_preview(
    desktop: &[Screen],
    target: &Target,
    mode: Mode,
    decisions: &Receiver<Decision>,
    report: &impl Fn(Update),
) -> Result<&'static str, String> {
    let before = selected(desktop, target)?.active();
    let expected = before.with_mode(mode);
    let initial_mode = native::current_mode(target)?;
    let saved = native::saved_mode(target)?;
    if native::state(&initial_mode) != before || native::snapshot()? != desktop {
        return Err("The display settings changed. Review the current mode and try again.".into());
    }
    let candidate = native::supported_mode(target, before, mode)?;
    native::set_mode(target, candidate, Change::Test)?;

    // Revalidate after the test. The mode list and the GDI source name can
    // change while Windows processes a display connection.
    if native::snapshot()? != desktop
        || native::saved_mode(target)? != saved
        || native::state(&native::current_mode(target)?) != before
    {
        return Err("The display settings changed. Review the current mode and try again.".into());
    }
    if decisions.try_recv() != Err(mpsc::TryRecvError::Empty) {
        return Ok("Display preview canceled.");
    }

    let deadline = Instant::now() + PREVIEW_LENGTH;
    let result: Result<Outcome, String> = (|| {
        native::set_mode(target, candidate, Change::Preview)?;
        let preview = native::snapshot()?;
        if !matches_preview(desktop, &preview, target, expected) {
            return Err("Windows changed the display layout during the preview.".into());
        }
        report(Update::Active(deadline));
        let decision = decisions
            .recv_timeout(deadline.saturating_duration_since(Instant::now()))
            .ok();
        if !can_keep(decision, Instant::now(), deadline) {
            return Ok(if decision == Some(Decision::Revert) {
                Outcome::Reverted
            } else {
                Outcome::Expired
            });
        }
        if native::snapshot()? != preview
            || native::saved_mode(target)? != saved
            || native::state(&native::current_mode(target)?) != expected
        {
            return Err(
                "The display settings changed during the preview. The mode could not be kept."
                    .into(),
            );
        }
        if !can_keep(Some(Decision::Keep), Instant::now(), deadline) {
            return Ok(Outcome::Expired);
        }
        native::set_mode(target, candidate, Change::Keep)?;
        Ok(Outcome::Saved)
    })();

    if matches!(result, Ok(Outcome::Saved)) {
        return Ok("Display mode saved.");
    }
    match (result, restore(target, initial_mode, expected, saved)) {
        (Ok(_), Err(rollback)) => Err(rollback),
        (Err(error), Err(rollback)) => Err(format!("{error} {rollback}")),
        (Err(error), Ok(())) => Err(error),
        (Ok(Outcome::Expired), Ok(())) => Ok("Preview ended. Previous display mode restored."),
        (Ok(Outcome::Reverted), Ok(())) => Ok("Previous display mode restored."),
        (Ok(Outcome::Saved), Ok(())) => unreachable!("a saved mode needs no restoration"),
    }
}

fn selected<'a>(desktop: &'a [Screen], target: &Target) -> Result<&'a Screen, String> {
    desktop
        .iter()
        .find(|screen| screen.target().as_ref() == Some(target))
        .ok_or_else(|| "The selected display’s connection changed.".into())
}

fn matches_preview(
    before: &[Screen],
    after: &[Screen],
    target: &Target,
    expected: ModeState,
) -> bool {
    before.len() == after.len()
        && before.iter().zip(after).all(|(original, preview)| {
            original.same_outputs(preview)
                && preview.active()
                    == if preview.target().as_ref() == Some(target) {
                        expected
                    } else {
                        original.active()
                    }
        })
}

fn can_keep(decision: Option<Decision>, now: Instant, deadline: Instant) -> bool {
    decision == Some(Decision::Keep) && now < deadline
}

fn restore(
    target: &Target,
    previous: DEVMODEW,
    expected: ModeState,
    saved: ModeState,
) -> Result<(), String> {
    let restore = || -> Result<(), String> {
        let stored = native::saved_mode(target)?;
        let current = native::state(&native::current_mode(target)?);
        let previous_state = native::state(&previous);
        if !restore_needed(previous_state, expected, current, saved, stored)? {
            return Ok(());
        }
        native::set_mode(target, previous, Change::Restore)?;
        if native::state(&native::current_mode(target)?) != previous_state {
            return Err("Windows did not report the previous mode after restoring it.".into());
        }
        Ok(())
    };
    restore()
        .map_err(|error: String| format!("Could not restore the previous display mode. {error}"))
}

fn restore_needed(
    previous: ModeState,
    previewed: ModeState,
    current: ModeState,
    saved: ModeState,
    stored: ModeState,
) -> Result<bool, &'static str> {
    if current == previous {
        return Ok(false);
    }
    if current != previewed || stored != saved {
        return Err("Windows now reports different display settings.");
    }
    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_timely_explicit_keep_can_save() {
        let start = Instant::now();
        let deadline = start + PREVIEW_LENGTH;
        assert!(can_keep(Some(Decision::Keep), start, deadline));
        assert!(!can_keep(Some(Decision::Keep), deadline, deadline));
        assert!(!can_keep(
            Some(Decision::Keep),
            deadline + Duration::from_secs(1),
            deadline,
        ));
        assert!(!can_keep(Some(Decision::Revert), start, deadline));
        assert!(!can_keep(None, start, deadline));
    }

    #[test]
    fn rollback_restores_only_the_mode_owned_by_the_preview() {
        let fake_mode = |width| {
            native::state(&DEVMODEW {
                dmPelsWidth: width,
                dmPelsHeight: 1080,
                dmDisplayFrequency: 60,
                ..Default::default()
            })
        };
        let previous = fake_mode(1920);
        let previewed = fake_mode(1600);
        let external = fake_mode(1440);
        assert_eq!(
            restore_needed(previous, previewed, previewed, previous, previous),
            Ok(true)
        );
        assert_eq!(
            restore_needed(previous, previewed, previous, previous, previous),
            Ok(false)
        );
        assert!(restore_needed(previous, previewed, external, previous, previous).is_err());
        assert!(restore_needed(previous, previewed, previewed, previous, external).is_err());
    }
}
