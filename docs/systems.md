# The roadmap on each system

On Windows today you get the taskbar with Start, search, the tray, sound, network, the calendar and settings beside your own desktop, in a preview release that is older than much of this list; a lot of the newer Windows code has only been built. On a Mac you get nothing to install: no Mac build exists. Linux has the most, as a preview you build yourself, and it has mainly run in the test box.

**Linux** is the taskbar and desktop on a desktop you already have. **Our session** is the whole desktop with our own window manager. The states are *yes*, *partly* with the reason, *no*, *does not apply* and *not known*. *Yes* means it was tried, mostly with made-up devices in the test box. The details are in the [status table of the roadmap](roadmap.md#progress).

## 1. Shared parts

| No. | What | Linux | Our session | Windows | macOS |
| --- | --- | --- | --- | --- | --- |
| F-01 | Big files split | partly (some still large) | partly (some still large) | partly (ten Windows files) | not known |
| F-02 | Pages register themselves | yes | yes | yes | no |
| F-03 | One options file | yes | yes | partly (built, never tried) | no |
| F-04 | One motion kit | yes | yes | not known | no |
| F-05 | Sealed test box | yes | yes | no | no |
| F-06 | Picture tests | yes | yes | no | no |
| F-07 | One list of actions | yes | yes | partly (built, never tried) | no |

## 2. Headers and window frames

| No. | What | Linux | Our session | Windows | macOS |
| --- | --- | --- | --- | --- | --- |
| H-01 | One header definition | yes | yes | partly (built, never tried) | partly (built, never tried) |
| H-02 | Header in Wiz apps | yes | yes | yes | not known |
| H-03 | Header on dialogs | yes | yes | not known | not known |
| H-04 | Header bar behaves | no | yes | does not apply | does not apply |
| H-05 | Base for window manager | does not apply | yes | does not apply | does not apply |
| H-06 | Header on other apps | no | partly (only in tests) | does not apply | does not apply |
| H-07 | Apps with own bar | yes | yes | no | no |
| H-08 | Bar colors on Windows | does not apply | does not apply | no | does not apply |
| H-09 | Header on macOS | does not apply | does not apply | does not apply | not known |
| H-10 | Header check | yes | partly (only by hand) | no | no |
| H-11 | Colors in Qt apps | partly (some Qt differ) | partly (some Qt differ) | does not apply | does not apply |
| H-12 | One focus look | partly (own apps only) | yes | partly (own apps only) | partly (own apps only) |

## 3. Motion

| No. | What | Linux | Our session | Windows | macOS |
| --- | --- | --- | --- | --- | --- |
| M-01 | Start rises and fades | yes | partly (speed not measured) | partly (built, never tried) | no |
| M-02 | Panels grow from buttons | yes | yes | partly (built, never tried) | no |
| M-03 | Panels reshape | yes | yes | partly (built, never tried) | no |
| M-04 | Settings pages slide | yes | yes | partly (built, never tried) | no |
| M-05 | Smooth "More options" | yes | yes | partly (built, never tried) | no |
| M-06 | Icons come and go | yes | yes | partly (built, never tried) | no |
| M-07 | Pressed icon pulses | yes | yes | partly (built, never tried) | no |
| M-08 | Icons make room | yes | yes | partly (built, never tried) | no |
| M-09 | Previews glide | yes | yes | partly (built, never tried) | no |
| M-10 | Notifications slide and stack | yes | yes | partly (built, never tried) | no |
| M-11 | Controls ease in place | yes | yes | partly (built, never tried) | no |
| M-12 | Search results move smoothly | yes | yes | partly (built, never tried) | no |
| M-13 | Desktop icons settle | yes | yes | no | no |
| M-14 | Volume and brightness bar | no | yes | does not apply | does not apply |
| M-15 | Windows open and close | no | yes | does not apply | does not apply |
| M-16 | Workspaces slide | no | partly (only in tests) | does not apply | does not apply |
| M-17 | Speed test for motion | partly (processor drawing only) | partly (processor drawing only) | no | no |

## 4. Taskbar

| No. | What | Linux | Our session | Windows | macOS |
| --- | --- | --- | --- | --- | --- |
| T-01 | Hide the taskbar | yes | yes | no | no |
| T-02 | Three bar heights | yes | yes | partly (built, never tried) | no |
| T-03 | Group windows by app | yes | yes | partly (built, never tried) | no |
| T-04 | Counts on app icons | yes | not known | not known | no |
| T-05 | Middle click and wheel | yes | yes | partly (built, never tried) | no |
| T-06 | Super and a number | yes | partly (no numbers shown) | no | no |
| T-07 | Peek at a window | no | yes | not known | no |
| T-08 | Drop files on icons | yes | partly (Wayland not tried) | not known | no |
| T-09 | Recent files in menu | yes | yes | no | no |
| T-10 | Clock choices | yes | yes | partly (built, never tried) | no |
| T-11 | Battery text | yes | yes | not known | no |
| T-12 | Taskbar on each display | partly (two halves tried) | partly (two halves tried) | partly (no window choice) | no |
| T-13 | Old tray icons | yes | yes | does not apply | does not apply |
| T-14 | Order tray icons | yes | yes | not known | no |
| T-15 | Network icon | yes | yes | not known | no |
| T-16 | Small meters | partly (graphics meter untried) | partly (graphics meter untried) | not known | no |
| T-17 | Bar on any edge | yes | yes | no | no |
| T-18 | Buttons under preview | yes | not known | no | no |
| T-19 | Windows show at once | yes | yes | partly (built, never tried) | no |

## 5. Start and search

| No. | What | Linux | Our session | Windows | macOS |
| --- | --- | --- | --- | --- | --- |
| S-01 | Find single options | yes | yes | partly (own pages only) | no |
| S-02 | Calculate and convert | yes | yes | partly (built, never tried) | no |
| S-03 | Run a command | yes | yes | partly (built, never tried) | no |
| S-04 | Recent apps and files | yes | yes | no | no |
| S-05 | Folders for pins | yes | yes | partly (built, never tried) | no |
| S-06 | Actions on results | yes | yes | partly (admin not tried) | no |
| S-07 | Fast file search | partly (just over goal) | partly (just over goal) | not known | no |
| S-08 | Quick actions | yes | yes | partly (lock, sleep, mute) | no |
| S-09 | Learn from use | yes | yes | no | no |
| S-10 | Start sizes | yes | yes | partly (built, never tried) | no |
| S-11 | End program by name | yes | yes | partly (built, never tried) | no |
| S-12 | Search inside files | partly (some need tools) | partly (some need tools) | no | no |
| S-13 | Leave out, keep top | yes | yes | partly (built, never tried) | no |
| S-14 | Short codes to text | yes | partly (newer apps only) | partly (one app tried) | no |
| S-15 | Launcher in the middle | yes | yes | yes | no |

## 6. Panels and notifications

| No. | What | Linux | Our session | Windows | macOS |
| --- | --- | --- | --- | --- | --- |
| Q-01 | Movable tiles | yes | yes | not known | no |
| Q-02 | Choose speaker, microphone | yes | yes | not known | no |
| Q-03 | Player controls | yes | yes | no | no |
| Q-04 | Notification center | yes | yes | no | no |
| Q-05 | Quiet mode | yes | yes | does not apply | does not apply |
| Q-06 | Calendar events | yes | yes | partly (built, never tried) | no |
| Q-07 | Week numbers, city clocks | yes | yes | partly (built, never tried) | no |
| Q-08 | Battery panel | yes | yes | no | no |
| Q-09 | Remove USB drives | yes | yes | no | no |
| Q-10 | Microphone and camera sign | partly (cannot stop sharing) | partly (cannot stop sharing) | no | no |
| Q-11 | Timer, alarm, stopwatch | yes | yes | no | no |

## 7. Desktop

| No. | What | Linux | Our session | Windows | macOS |
| --- | --- | --- | --- | --- | --- |
| D-01 | Add and move widgets | yes | yes | partly (three fixed cards) | no |
| D-02 | More widgets | yes | yes | no | no |
| D-03 | Drag files out | partly (only GTK tried) | partly (no Wayland yet) | no | no |
| D-04 | Icon size and sorting | yes | yes | no | no |
| D-05 | Wallpapers | yes | yes | partly (built, never tried) | no |
| D-06 | New from template | yes | yes | no | no |
| D-07 | Trash with restore | yes | yes | not known | no |
| D-08 | Several displays | partly (simulated displays only) | partly (simulated displays only) | not known | no |
| D-09 | Video wallpaper | partly (only in tests) | partly (only in tests) | no | no |

## 8. Windows and workspaces

| No. | What | Linux | Our session | Windows | macOS |
| --- | --- | --- | --- | --- | --- |
| W-01 | Alt+Tab with pictures | no | partly (only in tests) | no | no |
| W-02 | Overview of windows | yes | partly (only in tests) | no | no |
| W-03 | Snap areas | no | partly (only in tests) | no | no |
| W-04 | Snap assist | not known | partly (only in tests) | no | no |
| W-05 | Sets of windows | yes | yes | partly (built, never tried) | no |
| W-06 | Remember places | no | partly (displays not tried) | no | no |
| W-07 | On top, see-through | no | partly (only in tests) | no | no |
| W-08 | Rules for apps | yes | yes | partly (built, never tried) | no |
| W-09 | App not answering | no | partly (only in tests) | does not apply | does not apply |
| W-10 | Windows stick to edges | no | partly (only in tests) | no | no |
| W-11 | Tile all windows | no | partly (only in tests) | no | no |
| W-12 | Snapped groups | no | yes | no | no |

## 9. Settings that replace the system's own

| No. | What | Linux | Our session | Windows | macOS |
| --- | --- | --- | --- | --- | --- |
| C-01 | Disks | partly (made-up drives only) | partly (made-up drives only) | no | no |
| C-02 | Format and partition | partly (no partition changes) | partly (no partition changes) | no | no |
| C-03 | Online accounts | partly (made-up accounts only) | partly (made-up accounts only) | no | no |
| C-04 | App sources | yes | yes | does not apply | does not apply |
| C-05 | Drivers | partly (needs extra tool) | partly (needs extra tool) | no | no |
| C-06 | Restore a snapshot | partly (needs extra tool) | partly (needs extra tool) | no | no |
| C-07 | Color profiles | partly (made-up devices only) | partly (made-up devices only) | no | no |
| C-08 | Drawing tablets | partly (made-up devices only) | partly (made-up devices only) | no | no |
| C-09 | Thunderbolt and docks | partly (made-up devices only) | partly (made-up devices only) | no | no |
| C-10 | Computer start menu | partly (GRUB computers only) | partly (GRUB computers only) | does not apply | does not apply |
| C-11 | Fingerprints | partly (no real reader) | partly (no real reader) | no | no |
| C-12 | App permissions | partly (made-up apps only) | partly (made-up apps only) | no | no |
| C-13 | Open files with | yes | yes | no | no |
| C-14 | Hardware and reports | yes | yes | no | no |
| C-15 | What I changed | partly (some not listed) | partly (some not listed) | no | no |
| C-16 | Save and load settings | partly (some left out) | partly (some left out) | no | no |
| C-17 | Welcome guide | yes | yes | partly (from About only) | no |
| C-18 | Old settings gone | partly (depends on desktop) | yes | no | no |
| C-19 | Safety net | yes | yes | partly (display changes only) | no |
| C-20 | Same pages on Windows | does not apply | does not apply | partly (built, never changed) | does not apply |
| C-21 | Same pages on macOS | does not apply | does not apply | does not apply | no |
| C-22 | Scanners | partly (no real scanner) | partly (no real scanner) | no | no |
| C-23 | Night light | partly (system's own light) | partly (only in tests) | partly (built, never tried) | partly (system's own light) |
| C-24 | Data used | partly (not yet compared) | partly (not yet compared) | no | no |

## 10. Lock screen, sign-in and security

| No. | What | Linux | Our session | Windows | macOS |
| --- | --- | --- | --- | --- | --- |
| L-01 | Lock screen | does not apply | partly (off until reviewed) | does not apply | does not apply |
| L-02 | Lock screen contents | does not apply | partly (made-up player tried) | does not apply | does not apply |
| L-03 | Sign-in screen | partly (off until reviewed) | partly (off until reviewed) | does not apply | does not apply |
| L-04 | Security keys | no | no | no | no |
| L-05 | Lock on key removal | no | no | no | no |
| L-06 | Administrator password window | no | no | no | no |
| L-07 | Windows lock screen | does not apply | does not apply | no | does not apply |
| L-08 | Keyring passwords | partly (made-up keyring only) | partly (made-up keyring only) | no | no |

## 11. Files and everyday tools

| No. | What | Linux | Our session | Windows | macOS |
| --- | --- | --- | --- | --- | --- |
| A-01 | Copying with progress | yes | yes | partly (simple copies only) | no |
| A-02 | Trash, network, cloud | partly (only the Trash) | partly (only the Trash) | not known | no |
| A-03 | Archives | partly (needs ZipWiz installed) | partly (needs ZipWiz installed) | partly (built, never tried) | no |
| A-04 | Quick look | yes | yes | partly (fewer file kinds) | no |
| A-05 | Open and save window | partly (some apps only) | partly (some apps only) | does not apply | does not apply |
| A-06 | Screenshots | yes | yes | does not apply | does not apply |
| A-07 | Record the screen | partly (WebM video only) | partly (WebM video only) | does not apply | does not apply |
| A-08 | Clipboard history | yes | yes | partly (built, never tried) | no |
| A-09 | Emoji and symbols | yes | partly (some apps copy) | does not apply | does not apply |
| A-10 | Color picker, text | yes | partly (built, never tried) | no | no |
| A-11 | TaskWiz from taskbar | yes | yes | does not apply | does not apply |
| A-12 | Install apps | partly (only Wiz apps) | partly (only Wiz apps) | partly (only Wiz apps) | no |
| A-13 | Viewer | yes | yes | partly (built, never tried) | no |
| A-14 | Whole page screenshot | yes | yes | no | no |
| A-15 | Floating screenshot | yes | yes | no | no |
| A-16 | Who uses a file | yes | yes | partly (built, never tried) | no |
| A-17 | Clean up files | partly (made-up folder only) | partly (made-up folder only) | no | no |

## 12. Solid, fast and for everyone

| No. | What | Linux | Our session | Windows | macOS |
| --- | --- | --- | --- | --- | --- |
| X-01 | Restart after crash | yes | yes | partly (built, never tried) | no |
| X-02 | Safe mode | partly (sizes stay saved) | partly (sizes stay saved) | not known | no |
| X-03 | Resource limits | partly (no memory limit) | partly (no memory limit) | not known | no |
| X-04 | Keyboard only | partly (some gaps remain) | partly (some gaps remain) | not known | no |
| X-05 | Screen reader | partly (never listened to) | partly (never listened to) | not known | not known |
| X-06 | Light and contrast | yes | yes | partly (built, never tried) | no |
| X-07 | Languages | no | no | no | no |
| X-08 | Sharp, mixed displays | partly (no mixed scales) | partly (unit tests only) | not known | no |
| X-09 | Touch and tablets | partly (no finger tried) | partly (made-up screen only) | partly (built, never tried) | no |
| X-10 | Real computers | not known | partly (not yet used) | not known | no |
| X-11 | Outside security review | no | no | no | no |
| X-12 | Log for reports | yes | yes | not known | no |
| X-13 | Try without installing | yes | does not apply | no | no |
| X-14 | Old taskbar returns | yes | yes | partly (decision tested only) | no |

## 13. Systems and releases

| No. | What | Linux | Our session | Windows | macOS |
| --- | --- | --- | --- | --- | --- |
| R-01 | Checks for changes | yes | yes | partly (no picture tests) | no |
| R-02 | Linux packages | yes | partly (sign-in not tried) | does not apply | does not apply |
| R-03 | Wayland as main | does not apply | no | does not apply | does not apply |
| R-04 | Background updates | no | no | partly (no key yet) | no |
| R-05 | macOS app | does not apply | does not apply | does not apply | no |
| R-06 | This table | yes | yes | yes | yes |
| R-07 | One installer | partly (separate package files) | partly (separate package files) | yes | no |
| R-08 | Signed downloads | not known | not known | no | no |
| R-09 | Help with pictures | yes | yes | partly (no Windows pictures) | no |

## 14. Look and design

| No. | What | Linux | Our session | Windows | macOS |
| --- | --- | --- | --- | --- | --- |
| G-01 | One design file | not known | not known | not known | not known |
| G-02 | Missing controls | not known | not known | not known | no |
| G-03 | Control gallery | partly (only started yet) | partly (only started yet) | partly (only started yet) | partly (only started yet) |
| G-04 | Fresh look drafts | partly (Settings comes later) | partly (Settings comes later) | partly (built, never tried) | no |
| G-05 | Depth and shine | yes | yes | partly (built, never tried) | no |
| G-06 | Saved looks | yes | yes | partly (no picture, file) | no |
| G-07 | Color from wallpaper | yes | yes | partly (built, never tried) | no |
| G-08 | Complete icons | partly (few own signs) | partly (few own signs) | not known | no |
| G-09 | Text sizes, density | partly (some names cut) | partly (never tried there) | partly (built, never tried) | no |
| G-10 | Springs | yes | yes | partly (built, never tried) | no |
| G-11 | Our own wallpapers | yes | yes | partly (built, never tried) | no |
| G-12 | Pointer and sounds | yes | yes | partly (built, never tried) | no |
| G-13 | Design rules | yes | yes | yes | yes |
| G-14 | Drawings beside choices | partly (mostly, not all) | partly (mostly, not all) | partly (built, never tried) | no |
