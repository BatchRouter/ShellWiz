//! Snap layouts shared by every system.

/// A rectangle in physical pixels: left, top, right, bottom.
pub type Bounds = [i32; 4];

#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Command {
    Picker,
    Left,
    Right,
    TopLeft,
    TopRight,
    BottomLeft,
    BottomRight,
    LeftThird,
    CenterThird,
    RightThird,
    WideLeft,
    WideRight,
    Maximize,
    Restore,
}

/// How a window opens, and where. What is not given stays as usual.
#[derive(Clone, Debug, Default, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct Manner {
    /// Counted from 0.
    pub workspace: Option<usize>,
    /// On all workspaces.
    pub everywhere: bool,
    /// The plug of a display, for example "DP-1".
    pub display: Option<String>,
    /// Its place with the header, counted from the corner of the display.
    pub area: Option<Bounds>,
    pub part: Option<Command>,
    pub maximized: bool,
    pub minimized: bool,
    pub on_top: bool,
    /// In percent.
    pub solid: Option<u8>,
}

/// The choices in the snap picker, in reading order.
pub const OPTIONS: [(Command, &str); 13] = [
    (Command::Left, "Left half"),
    (Command::Right, "Right half"),
    (Command::WideLeft, "Left ⅔"),
    (Command::WideRight, "Right ⅔"),
    (Command::Maximize, "Maximize"),
    (Command::TopLeft, "Top left"),
    (Command::TopRight, "Top right"),
    (Command::BottomLeft, "Bottom left"),
    (Command::BottomRight, "Bottom right"),
    (Command::Restore, "Restore"),
    (Command::LeftThird, "Left third"),
    (Command::CenterThird, "Center third"),
    (Command::RightThird, "Right third"),
];

/// The part next to this one, when one other window can fill the rest.
#[cfg(target_os = "linux")]
pub fn rest(command: Command) -> Option<Command> {
    Some(match command {
        Command::Left => Command::Right,
        Command::Right => Command::Left,
        Command::WideLeft => Command::RightThird,
        Command::WideRight => Command::LeftThird,
        Command::LeftThird => Command::WideRight,
        Command::RightThird => Command::WideLeft,
        _ => return None,
    })
}

/// The part of a work area that a layout covers.
pub fn zone(command: Command, work: Bounds) -> Option<Bounds> {
    let [left, top, right, bottom] = work;
    let (begin, end, divisions) = match command {
        Command::Left | Command::TopLeft | Command::BottomLeft => (0, 1, 2),
        Command::Right | Command::TopRight | Command::BottomRight => (1, 2, 2),
        Command::LeftThird => (0, 1, 3),
        Command::CenterThird => (1, 2, 3),
        Command::RightThird => (2, 3, 3),
        Command::WideLeft => (0, 2, 3),
        Command::WideRight => (1, 3, 3),
        Command::Maximize => return Some(work),
        Command::Picker | Command::Restore => return None,
    };
    let at = |units: i32| {
        left + (i64::from(right - left) * i64::from(units) / i64::from(divisions)) as i32
    };
    let middle = top + (bottom - top) / 2;
    let (top, bottom) = match command {
        Command::TopLeft | Command::TopRight => (top, middle),
        Command::BottomLeft | Command::BottomRight => (middle, bottom),
        _ => (top, bottom),
    };
    Some([at(begin), top, at(end), bottom])
}
