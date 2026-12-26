use super::*;
use std::sync::mpsc::Sender;

struct Fake {
    calls: Vec<String>,
    send: Sender<Signal>,
    signals: Receiver<Signal>,
    /// What it says once something was started.
    says: Vec<(&'static str, bool)>,
    refuse: Option<&'static str>,
}

fn fake(says: Vec<(&'static str, bool)>) -> Fake {
    let (send, signals) = channel();
    Fake {
        calls: Vec::new(),
        send,
        signals,
        says,
        refuse: None,
    }
}

impl Reader for Fake {
    fn claim(&mut self) -> Result<(), String> {
        self.calls.push("Claim".into());
        Ok(())
    }

    fn call(&mut self, method: &str, _: Option<&str>) -> Result<(), String> {
        self.calls.push(method.into());
        if self.refuse == Some(method) {
            return Err("No.".into());
        }
        if method.ends_with("Start") {
            for &(status, done) in &self.says {
                let _ = self.send.send(Signal::Status(status.into(), done));
            }
        }
        Ok(())
    }

    fn signals(&mut self) -> &Receiver<Signal> {
        &self.signals
    }

    fn release(&mut self) {
        self.calls.push("Release".into());
    }
}

#[test]
fn every_status_has_its_meaning() {
    assert_eq!(enroll_step("enroll-stage-passed"), Step::Passed);
    assert_eq!(enroll_step("enroll-completed"), Step::Done);
    for status in [
        "enroll-retry-scan",
        "enroll-swipe-too-short",
        "enroll-finger-not-centered",
        "enroll-remove-and-retry",
    ] {
        assert!(matches!(enroll_step(status), Step::Again(_)), "{status}");
    }
    for status in [
        "enroll-failed",
        "enroll-data-full",
        "enroll-disconnected",
        "enroll-unknown-error",
        "enroll-duplicate",
        "something-new",
    ] {
        assert!(matches!(enroll_step(status), Step::Failed(_)), "{status}");
    }
    assert_eq!(verify_step("verify-match"), Step::Done);
    assert_eq!(verify_step("verify-no-match"), Step::Unknown);
    for status in [
        "verify-retry-scan",
        "verify-swipe-too-short",
        "verify-finger-not-centered",
        "verify-remove-and-retry",
    ] {
        assert!(matches!(verify_step(status), Step::Again(_)), "{status}");
    }
    for status in ["verify-disconnected", "verify-unknown-error"] {
        assert!(matches!(verify_step(status), Step::Failed(_)), "{status}");
    }
}

#[test]
fn adding_counts_the_touches_and_gives_the_reader_back() {
    let mut reader = fake(vec![
        ("enroll-stage-passed", false),
        ("enroll-finger-not-centered", false),
        ("enroll-stage-passed", false),
        ("enroll-completed", true),
    ]);
    let watch = Watch::default();
    let end = enroll(&mut reader, &watch, "left-thumb");
    assert_eq!(end, Ok(End::Added));
    assert_eq!(watch.passed.load(Ordering::Relaxed), 2);
    assert_eq!(
        reader.calls,
        ["Claim", "EnrollStart", "EnrollStop", "Release"]
    );
}

#[test]
fn leaving_the_page_gives_the_reader_back() {
    let mut reader = fake(Vec::new());
    let watch = Watch::default();
    watch.stop.store(true, Ordering::Relaxed);
    assert_eq!(enroll(&mut reader, &watch, "left-thumb"), Ok(End::Stopped));
    assert_eq!(reader.calls.last().unwrap(), "Release");
    // Also when the page was simply not drawn any more.
    let watch = Watch::default();
    if let Some(before) = Instant::now().checked_sub(UNSEEN * 2) {
        *held(&watch.seen) = before;
        let mut reader = fake(Vec::new());
        assert_eq!(verify(&mut reader, &watch, &[]), Ok(End::Stopped));
        assert_eq!(
            reader.calls,
            ["Claim", "VerifyStart", "VerifyStop", "Release"]
        );
    }
}

#[test]
fn a_failure_gives_the_reader_back_too() {
    let mut reader = fake(vec![("enroll-data-full", true)]);
    assert!(enroll(&mut reader, &Watch::default(), "left-thumb").is_err());
    assert_eq!(reader.calls.last().unwrap(), "Release");
    let mut reader = fake(Vec::new());
    reader.refuse = Some("DeleteEnrolledFinger");
    assert!(remove(&mut reader, "left-thumb").is_err());
    assert_eq!(reader.calls, ["Claim", "DeleteEnrolledFinger", "Release"]);
}

#[test]
fn a_test_names_the_finger_only_when_it_is_known() {
    let one = vec!["left-thumb".to_owned()];
    let two = vec!["left-thumb".to_owned(), "right-thumb".to_owned()];
    let test = |saved: &[String], status| {
        let mut reader = fake(vec![(status, true)]);
        verify(&mut reader, &Watch::default(), saved)
    };
    assert_eq!(
        test(&one, "verify-match"),
        Ok(End::Matched(Some("left-thumb".into())))
    );
    assert_eq!(test(&two, "verify-match"), Ok(End::Matched(None)));
    assert_eq!(test(&two, "verify-no-match"), Ok(End::NoMatch));
    let mut reader = fake(vec![("verify-match", true)]);
    let _ = reader.send.send(Signal::Selected("right-thumb".into()));
    assert_eq!(
        verify(&mut reader, &Watch::default(), &two),
        Ok(End::Matched(Some("right-thumb".into())))
    );
}

#[test]
fn only_what_is_set_up_is_claimed() {
    let folder = std::env::temp_dir().join(format!("shellwiz-pam-test-{}", std::process::id()));
    std::fs::create_dir_all(&folder).unwrap();
    let set = |name: &str, text: &str| std::fs::write(folder.join(name), text).unwrap();
    set(
        "common-auth",
        "# auth sufficient pam_fprintd.so\nauth required pam_unix.so\n",
    );
    assert!(used_in(&folder).contains("not set up"));
    set("lightdm", "auth sufficient pam_fprintd.so\n");
    assert!(used_in(&folder).contains("some places"));
    set(
        "common-auth",
        "auth [success=2] pam_fprintd.so max-tries=1\n",
    );
    assert!(used_in(&folder).contains("asks for your password"));
    std::fs::remove_dir_all(folder).unwrap();
}
