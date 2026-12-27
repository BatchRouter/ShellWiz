use super::*;

fn key(service: &str, path: &str) -> Option<Key> {
    Some(Key {
        service: service.into(),
        path: path.into(),
    })
}

#[test]
fn every_registration_form_is_understood() {
    let bus = "org.kde.StatusNotifierItem-12-1";
    assert_eq!(registration(bus, ":1.9"), key(bus, DEFAULT_PATH));
    assert_eq!(registration("/org/a/b", ":1.9"), key(":1.9", "/org/a/b"));
    assert_eq!(registration(":1.5/org/a", ""), key(":1.5", "/org/a"));
    assert_eq!(registration("", ":1.9"), None);
    assert_eq!(registration("not a name", ":1.9"), None);
    assert_eq!(registration("/bad//path", ":1.9"), None);
}

#[test]
fn an_item_is_named_and_shows_its_attention_icon() {
    let owned = |value: Value<'static>| OwnedValue::try_from(value).unwrap();
    let properties = HashMap::from([
        ("Id".to_owned(), owned("example".into())),
        ("Title".to_owned(), owned("".into())),
        ("Status".to_owned(), owned("NeedsAttention".into())),
        ("IconName".to_owned(), owned("calm".into())),
        ("AttentionIconName".to_owned(), owned("urgent".into())),
    ]);
    let live = live(test_key(), ":1.1".into(), properties);
    assert_eq!(live.item.name, "example");
    assert_eq!(live.item.picture.name, "urgent");
    assert!(!live.passive && live.menu.is_none());
}

#[test]
fn labels_keep_the_tooltip_below_the_title() {
    assert_eq!(
        label("Sync", "Sync\n3 files left", "s"),
        "Sync\n3 files left"
    );
    assert_eq!(label("", "Connected\nHome", "vpn"), "Connected\nHome");
    assert_eq!(label("", "", "vpn"), "vpn");
    assert_eq!(label("", "", ""), "Tray app");
}
