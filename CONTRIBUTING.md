# Contributing to ShellWiz

Base changes on the current `dev` branch. Open a pull request against `dev` and describe the affected shell modes. Maintainers promote verified revisions to `main` by pull request.

Use the native Windows x64 Rust toolchain. Run `cargo fmt --all -- --check`, `cargo clippy --release --locked --all-targets -- -D warnings`, `cargo test --release --locked` and `cargo build --release --locked --bins`. See the README for native testing and distribution. Test shell registration and recovery on disposable desktops. Keep login experiments in a separate test account or VM.

The CI also builds the desktop on Linux and looks at it: the job "Screens" runs `tests/box/screens.sh`, which measures the title bars, opens every settings page in the dark and light looks and opens and closes the panels. When it fails, the job says which window or page is wrong, and its `screen-pictures` artifact shows it. It needs no graphics card; see [tests/box](tests/box/README.md) to run it yourself.

Use the [shared design guide](https://github.com/BatchRouter/CoreWiz/blob/dev/AI/instructions/design.md) for palettes, controls and settings. Report issues with the Windows build, display scale and steps to reproduce. Remove personal filenames and window titles from logs and screenshots.


Search [existing issues](https://github.com/BatchRouter/ShellWiz/issues) before opening a **Bug report** or **Feature request**. Use the private channel in [SECURITY.md](SECURITY.md) for security reports.

Contributions are covered by the [project license](LICENSE). Please follow our [code of conduct](CODE_OF_CONDUCT.md).
