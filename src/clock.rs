//! Taskbar clock text.

/// The time, short date and long date shown by the taskbar.
pub fn text() -> (String, String, String) {
    let t = shellwiz::native::local_time();
    let month = [
        "",
        "January",
        "February",
        "March",
        "April",
        "May",
        "June",
        "July",
        "August",
        "September",
        "October",
        "November",
        "December",
    ][t.month as usize];
    let day = [
        "Sunday",
        "Monday",
        "Tuesday",
        "Wednesday",
        "Thursday",
        "Friday",
        "Saturday",
    ][t.weekday as usize];
    (
        format!("{:02}:{:02}", t.hour, t.minute),
        format!("{}, {} {}", &day[..3], t.day, &month[..3]),
        format!("{day}, {} {month}", t.day),
    )
}
