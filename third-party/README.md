# Changed copies of libraries

## eframe

- Version: 0.34.3, from [egui](https://github.com/emilk/egui) as published on crates.io.
- License: MIT or Apache-2.0, both in `eframe/`. The published package has no license files, so these are the usual texts.
- Used through `[patch.crates-io]` in `Cargo.toml`. It is not part of the workspace, so our checks do not look at it.
- Only `Cargo.toml`, `src` and `data` are copied.

### The changes

eframe gives a screen reader only the first window of a program. eframe 0.38.1 does the same. In `src/native/glow_integration.rs` every later window now gets its adapter in `initialize_window`: the window is created hidden, gets the adapter and is then shown, because the adapter cannot be added to a window that was already shown. Its place, size state and level are set again after showing, since X11 drops them for a hidden window. egui has one switch for all windows, so it now goes off only when no window is being read. Each part is marked with `ShellWiz:`.

Only the `glow` drawing path is changed, which is the one we use. The `wgpu` path is as published. It draws on a Windows without a graphics driver, so a screen reader reads only the first window there.

The menu key of the keyboard arrives as Shift+F10, in `on_window_event` of `src/native/epi_integration.rs`. egui 0.34.3 has no name for this key and drops it.

### Updating

Copy the new version's `Cargo.toml`, `src` and `data` over this folder, make the changes again where `ShellWiz:` marks it in the old copy, and set the version in the main `Cargo.toml` to match. Remove the copy once eframe does this itself.
