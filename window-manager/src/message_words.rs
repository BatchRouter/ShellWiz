//! The words on the line stay the same.
use super::*;

#[test]
fn the_words_stay_the_same() {
    let ask = Ask::Maximize { id: 7, on: true };
    let text = r#"{"do":"maximize","id":7,"on":true}"#;
    assert_eq!(serde_json::to_string(&ask).unwrap(), text);
    assert_eq!(serde_json::from_str::<Ask>(text).unwrap(), ask);
    let text = r#"{"do":"dress","title":"Bar","role":"bar","area":[0,0,8,4],"reserve":4}"#;
    assert!(matches!(
        serde_json::from_str(text).unwrap(),
        Ask::Dress {
            role: Role::Bar,
            area: Some([0, 0, 8, 4]),
            edge: Side::Bottom,
            ..
        }
    ));
    let text = r#"{"do":"mouse","speed":0.5,"even":null,"left_handed":true,"natural":false,"middle":false}"#;
    assert!(matches!(
        serde_json::from_str(text).unwrap(),
        Ask::Mouse(Pointing {
            left_handed: true,
            even: None,
            ..
        })
    ));
    let text =
        r#"{"do":"written","keys":[{"id":3,"keys":"<Super>Left","repeats":false,"locked":false}]}"#;
    assert!(matches!(
        serde_json::from_str(text).unwrap(),
        Ask::Written { keys } if keys[0].keys == "<Super>Left"
    ));
    for ask in [
        Ask::Touchpad(Pad::default()),
        Ask::Typing(Typing::default()),
        Ask::Habits(Habits::default()),
        Ask::Opening { at: Opening::Room },
        Ask::Corners {
            on: [true, false, false, true],
            rest: 250,
        },
        Ask::Swipes {
            workspaces: false,
            on: [true, false, true, false, false, true],
        },
        Ask::Night(Night::default()),
        Ask::Manners {
            apps: vec![("org.made.Up".into(), Manner::default())],
        },
        Ask::Pointer {
            theme: "Made up".into(),
            size: 32,
        },
    ] {
        let text = serde_json::to_string(&ask).unwrap();
        assert_eq!(serde_json::from_str::<Ask>(&text).unwrap(), ask);
    }
    assert!(serde_json::from_str::<Ask>(r#"{"do":"format"}"#).is_err());
}
