# Parts from other projects

We use what others have already solved, when their license allows it and it fits. Our own design stays: we take logic, data and calls to the system, not drawings.

## Rules

- Only from projects whose license fits Apache-2.0. Check the file itself too: parts of a project can come from somewhere else.
- The file names its source, the author and the license at the top. The license text goes into `notices/`, and `NOTICE` names the project.
- Read every line before it goes in, and take only what the feature needs. It then follows our own rules: tests, no crash on strange input, nothing slow while drawing.
- Shared code stays shared. Calls to one system go into the folder of that system.

## WinRust

[WinRust](https://github.com/HuhDept/WinRust) replaces the Windows desktop with programs written in Rust. License: MIT or Apache-2.0. Looked at in version e92668f.

Most of it calls Windows directly, so it helps us most on Windows. The first table works on every system.

| For | What we use | Items |
| --- | --- | --- |
| Start search | Calculator (in use, `src/calculator.rs`) | S-02 |
| Start search | Rules for excluded folders, and counting what is used | S-09, S-13 |
| Emoji | The table made from Unicode's list. It needs the Unicode license too | A-09 |
| Touchpad | Three-finger movements | W-02, M-16 |
| Windows | Snapping with the arrow keys, and groups of snapped windows | W-03, W-12 |
| Taskbar | Which windows share a button, and which pin they belong to | T-03 |
| Tools | Joining a scrolling page into one picture, and planning a recording | A-14, A-07 |
| Network icon | Choosing between signal, cable and "no internet" | T-15 |

| Only on Windows | Items |
| --- | --- |
| Tray icons when the old taskbar is not running | T-13 |
| Choosing the speaker and microphone | Q-02 |
| Joining new Wi-Fi networks | C-20 |
| Players, and batteries of mice and headsets | Q-03, Q-08 |
| App tasks in the right-click menu | T-09 |
| Display arrangement, night light and brightness | C-20, C-23, M-14 |
| Recording the screen, and text from a picture | A-07, A-10 |

We do not take anything that turns off protection, removes parts of the system for good, or runs downloaded code.
