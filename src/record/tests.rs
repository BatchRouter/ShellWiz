use super::*;
use std::path::Path;

fn request(picture: Picture, sound: Option<&'static str>, microphone: bool) -> String {
    arguments(&Request {
        picture,
        pointer: false,
        sound,
        microphone,
        codec: "opusenc",
        file: Path::new("/v/A b.webm"),
    })
    .join(" ")
}

#[test]
fn an_area_gets_even_sides() {
    let line = request(Picture::Part([10, 20, 111, 121]), None, false);
    assert!(line.starts_with(
        "-q -e webmmux name=out ! filesink buffer-mode=unbuffered location=/v/A b.webm"
    ));
    assert!(line.contains("show-pointer=false startx=10 starty=20 endx=109 endy=119"));
    assert!(!line.contains("pulsesrc") && !line.contains("videocrop"));
}

#[test]
fn a_window_is_named_and_cut_to_even_sides() {
    let odd = Picture::Window {
        id: 77,
        size: [301, 200],
    };
    let line = request(odd, None, false);
    assert!(line.contains("xid=77 ! video/x-raw,framerate=15/1 ! videocrop right=1 bottom=0"));
    let even = Picture::Window {
        id: 77,
        size: [300, 200],
    };
    assert!(!request(even, None, false).contains("videocrop"));
}

#[test]
fn pictures_that_are_fed_say_how_large_they_are() {
    let line = request(Picture::Fed([640, 480]), None, false);
    assert!(line.contains("fdsrc fd=0 blocksize=1228800 ! rawvideoparse format=rgba"));
    assert!(line.contains("width=640 height=480 framerate=15/1"));
}

#[test]
fn each_choice_of_sound_has_its_own_sources() {
    let whole = Picture::Part([0, 0, 4, 4]);
    let computer = request(whole, Some("a.monitor"), false);
    assert!(computer.contains("pulsesrc device=a.monitor ! audioconvert"));
    assert!(computer.contains("! opusenc ! queue ! out.") && !computer.contains("audiomixer"));
    let voice = request(whole, None, true);
    assert!(voice.contains("pulsesrc ! audioconvert") && !voice.contains("device="));
    let both = request(whole, Some("a.monitor"), true);
    assert_eq!(both.matches("pulsesrc").count(), 2);
    assert_eq!(both.matches("! mix.").count(), 2);
    assert!(both.contains("audiomixer name=mix ! audioconvert ! opusenc"));
}

#[test]
fn what_is_missing_is_said_in_plain_words() {
    let part = Picture::Part([0, 0, 4, 4]);
    assert_eq!(missing(part, true, true, |_| true), Vec::<&str>::new());
    let none = missing(part, true, false, |_| false);
    assert_eq!(
        none,
        [
            "the video format",
            "saving",
            "screen capture",
            "sound capture",
            "the sound format"
        ]
    );
    // Without sound nothing about sound is asked for.
    let silent = missing(part, false, false, |name| {
        !name.contains("enc") || name == "vp8enc"
    });
    assert!(silent.is_empty());
    // One of the two sound formats is enough.
    assert!(missing(part, true, false, |name| name != "opusenc").is_empty());
}

#[test]
fn a_name_says_when() {
    let time = shellwiz::LocalTime {
        year: 2026,
        month: 3,
        day: 7,
        hour: 9,
        minute: 5,
        second: 2,
        ..Default::default()
    };
    assert_eq!(name(time), "Recording 2026-03-07 09.05.02.webm");
}

#[test]
fn the_time_that_passed() {
    let text = |seconds| time_text(Duration::from_secs(seconds));
    assert_eq!(text(0), "0:00");
    assert_eq!(text(65), "1:05");
    assert_eq!(text(3599), "59:59");
    assert_eq!(text(3723), "1:02:03");
}

#[test]
fn it_stops_by_itself() {
    let start = Facts {
        free: Some(5_000_000_000),
        screens: vec![[0, 0, 100, 100]],
        window: Some([50, 50]),
        locked: false,
    };
    let area = Target::Area([0, 0, 10, 10]);
    let window = Target::Window {
        id: 1,
        area: [0, 0, 50, 50],
    };
    assert_eq!(ends(window, &start, &start), None);
    let changed = |change: fn(&mut Facts)| {
        let mut now = start.clone();
        change(&mut now);
        (ends(area, &start, &now), ends(window, &start, &now))
    };
    let both = |why| (Some(why), Some(why));
    assert_eq!(changed(|now| now.free = Some(999_999_999)), both(Why::Full));
    assert_eq!(changed(|now| now.free = None), (None, None));
    assert_eq!(changed(|now| now.locked = true), both(Why::Locked));
    assert_eq!(
        changed(|now| now.screens = vec![[0, 0, 200, 100]]),
        both(Why::Screen)
    );
    let resized = changed(|now| now.window = Some([60, 50]));
    assert_eq!(resized, (None, Some(Why::Window)));
    assert_eq!(changed(|now| now.window = None).1, Some(Why::Window));
}

#[test]
fn every_reason_has_a_word_and_a_sentence() {
    for (why, word, sentence) in Why::ALL {
        assert_eq!(Why::of(word), Some(why));
        assert_eq!(why.word(), word);
        assert_eq!(why.sentence(), sentence);
        assert!(sentence.ends_with('.'));
    }
    assert_eq!(Why::of("other"), None);
}

#[test]
fn the_microphone_is_never_kept() {
    let kept = Kept::default();
    assert!(!kept.sound && kept.pointer);
    let read = Kept::read(r#"{"sound": true, "microphone": true}"#);
    assert_eq!(
        read,
        Kept {
            sound: true,
            ..kept
        }
    );
    assert!(!serde_json::to_string(&read).unwrap().contains("microphone"));
    assert_eq!(Kept::read("broken"), kept);
}
