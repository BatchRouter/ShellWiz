use super::*;

#[test]
fn a_user_name_is_suggested_from_the_first_name() {
    assert_eq!(suggestion("Åsa Ek"), "asa");
    assert_eq!(suggestion("  O'Brien  "), "obrien");
    assert_eq!(suggestion(""), "");
}

#[test]
fn the_removal_question_names_what_is_lost() {
    let account = Account {
        name: "ann".into(),
        home: "/home/ann".into(),
        ..Account::default()
    };
    assert!(loss(&account, false).contains("files stay in /home/ann"));
    assert!(loss(&account, true).contains("everything in /home/ann is deleted"));
}
