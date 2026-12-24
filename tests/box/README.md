# Test box

Runs the desktop on a private screen, clicks through a case and saves pictures. It uses made-up devices and services, an empty home folder and no network, so it cannot change the computer.

```sh
cargo build
tests/box/run.sh sound
```

The pictures and logs are in `target/box/<case>`. The output lists every call that would have changed the system. Give each run its own display number to run several at once: `tests/box/run.sh network 42`.

You need `bwrap`, `Xwayland`, `muffin`, `xprop`, `xrandr`, `xwininfo`, Python with Pillow and the D-Bus module, and [labwc](https://labwc.github.io/) as an invisible screen. If labwc is not installed, set `LABWC_ROOT` to a folder with its unpacked package.

| Variable | Meaning |
| --- | --- |
| `SHELLWIZ` | The program to test. Default: `target/debug/shellwiz` |
| `LIMIT` | Seconds until the run is stopped. Default: 45 |
| `BOX_OUT` | Folder for the results |
| `SIZE` | Size of the screen. Default: `1440x900` |

## Files

| File | What it does |
| --- | --- |
| `pages/case_<name>.sh` | The clicks. `search <page id>` opens a page, `at X Y` clicks in the settings window and `shot N` saves a picture |
| `pages/before_<name>.sh` | Optional. Prepares files or services before the desktop starts |
| `pages/mock_<name>.py` | Made-up system services on a private bus. `log()` records each call |
| `pages/bin*` | Made-up commands. They write what they were asked to `$CALLS` |
| `pages/raw_<name>.sh` | A case that starts everything itself, such as `headers` |
| `xt.py` | Moves the pointer, clicks, types and saves the screen |
| `sheet.py` | Puts pictures side by side: `sheet.py out.png one.png two.png` |

`headers` fails with "WRONG HEIGHT" when the bar of another app does not have the height of ours. For everything else, look at the pictures.
