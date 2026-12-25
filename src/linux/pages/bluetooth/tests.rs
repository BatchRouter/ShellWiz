use super::*;

fn values<const N: usize>(pairs: [(&str, Value<'_>); N]) -> HashMap<String, OwnedValue> {
    pairs
        .into_iter()
        .map(|(name, value)| (name.to_owned(), value.try_to_owned().unwrap()))
        .collect()
}

fn object(
    path: &str,
    interfaces: Vec<(&str, HashMap<String, OwnedValue>)>,
) -> (OwnedObjectPath, Interfaces) {
    let path = ObjectPath::try_from(path).unwrap().into();
    let interfaces = interfaces
        .into_iter()
        .map(|(name, values)| (name.to_owned(), values))
        .collect();
    (path, interfaces)
}

#[test]
fn devices_of_the_first_adapter_are_read_and_sorted() {
    let objects = Objects::from([
        object(
            "/org/bluez/hci0",
            vec![(ADAPTER, values([("Powered", true.into())]))],
        ),
        object(
            "/org/bluez/hci1",
            vec![(ADAPTER, values([("Powered", false.into())]))],
        ),
        object(
            "/org/bluez/hci0/dev_B",
            vec![(
                DEVICE,
                values([("Alias", "11-22".into()), ("Paired", false.into())]),
            )],
        ),
        object(
            "/org/bluez/hci0/dev_A",
            vec![
                (
                    DEVICE,
                    values([
                        ("Alias", "Buds".into()),
                        ("Name", "Buds".into()),
                        ("Icon", "audio-headset".into()),
                        ("Paired", true.into()),
                        ("Connected", true.into()),
                    ]),
                ),
                (BATTERY, values([("Percentage", 70u8.into())])),
            ],
        ),
        object("/org/bluez/hci1/dev_C", vec![(DEVICE, values([]))]),
    ]);
    let state = state(&objects, Some(Block::Software)).unwrap();
    assert_eq!(state.adapter.path, "/org/bluez/hci0");
    // A powered adapter is not blocked.
    assert_eq!(state.adapter.block, None);
    assert_eq!(state.devices.len(), 2);
    assert!(!state.devices[0].named);
    let buds = &state.devices[1];
    assert_eq!((buds.kind, buds.battery), ("Headset", Some(70)));
    assert!(buds.named && buds.paired && buds.connected);
    assert_eq!(super::state(&Objects::new(), None), None);
}

#[test]
fn an_unpowered_adapter_says_why_it_is_blocked() {
    let adapter = |power: &str| {
        Objects::from([object(
            "/org/bluez/hci0",
            vec![(
                ADAPTER,
                values([("Powered", false.into()), ("PowerState", power.into())]),
            )],
        )])
    };
    let block = |power, radio| state(&adapter(power), radio).unwrap().adapter.block;
    assert_eq!(block("off", None), None);
    assert_eq!(block("off-blocked", None), Some(Block::Software));
    assert_eq!(block("off", Some(Block::Hardware)), Some(Block::Hardware));
}

#[test]
fn errors_become_plain_sentences() {
    let says = |name, detail| sentence(name, detail);
    assert!(says("org.bluez.Error.Failed", "br-connection-page-timeout").contains("not answer"));
    assert!(says("org.bluez.Error.Failed", "Page Timeout").contains("not answer"));
    assert!(says("org.bluez.Error.ConnectionAttemptFailed", "").contains("not answer"));
    assert!(says("org.bluez.Error.AuthenticationFailed", "").contains("code"));
    assert!(says("org.bluez.Error.InProgress", "").contains("busy"));
    assert!(says("org.bluez.Error.Failed", "br-connection-busy").contains("busy"));
    assert!(
        says(
            "org.bluez.Error.Failed",
            "br-connection-profile-unavailable"
        )
        .contains("support")
    );
    assert!(says("", "").contains("try again"));
}

#[test]
fn a_late_answer_never_reaches_the_next_question() {
    let dialogue = Dialogue::new(|| {});
    let waker = Waker::noop();
    let first = dialogue.ask(|question| Prompt::Enter {
        question,
        digits: true,
    });
    assert_eq!(dialogue.poll(first, waker), Poll::Pending);
    dialogue.answer(first, Some("1".into()));
    assert_eq!(dialogue.poll(first, waker), Poll::Ready(Some("1".into())));
    let second = dialogue.ask(|question| Prompt::Enter {
        question,
        digits: true,
    });
    dialogue.answer(first, Some("2".into()));
    assert_eq!(dialogue.poll(second, waker), Poll::Pending);
    dialogue.abandon();
    assert_eq!(dialogue.poll(second, waker), Poll::Ready(None));
    assert_eq!(dialogue.talk().prompt, None);
}

#[test]
fn only_the_chosen_and_the_paired_devices_are_allowed() {
    let agent = Agent {
        device: "/a".into(),
        known: HashSet::from(["/b".to_owned()]),
        dialogue: Dialogue::new(|| {}),
    };
    let path = |path: &'static str| ObjectPath::try_from(path).unwrap();
    assert!(agent.authorize_service(path("/a"), "u").is_ok());
    assert!(agent.authorize_service(path("/b"), "u").is_ok());
    assert!(agent.authorize_service(path("/c"), "u").is_err());
    assert!(agent.request_authorization(path("/b")).is_err());
    agent.dialogue.abandon();
    assert!(agent.request_authorization(path("/a")).is_err());
}

#[test]
fn a_passkey_is_at_most_six_digits() {
    assert_eq!(passkey(" 0042 "), Some(42));
    assert_eq!(passkey("1234567"), None);
    assert_eq!(passkey("12a"), None);
    assert_eq!(passkey(""), None);
}

#[test]
fn radio_switches_are_read_for_bluetooth_only() {
    let root = std::env::temp_dir().join(format!("shellwiz-rfkill-{}", std::process::id()));
    let radio = |name: &str, kind: &str, soft: &str, hard: &str| {
        let dir = root.join(name);
        std::fs::create_dir_all(&dir).unwrap();
        for (file, value) in [("type", kind), ("soft", soft), ("hard", hard)] {
            std::fs::write(dir.join(file), format!("{value}\n")).unwrap();
        }
    };
    radio("rfkill0", "wlan", "1", "1");
    radio("rfkill1", "bluetooth", "0", "0");
    assert_eq!(rfkill(&root), None);
    radio("rfkill1", "bluetooth", "1", "0");
    assert_eq!(rfkill(&root), Some(Block::Software));
    radio("rfkill1", "bluetooth", "1", "1");
    assert_eq!(rfkill(&root), Some(Block::Hardware));
    for name in ["rfkill0", "rfkill1"] {
        for file in ["type", "soft", "hard"] {
            std::fs::remove_file(root.join(name).join(file)).unwrap();
        }
        std::fs::remove_dir(root.join(name)).unwrap();
    }
    std::fs::remove_dir(root).unwrap();
}
