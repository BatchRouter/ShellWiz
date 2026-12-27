#!/usr/bin/env bash
# Runs ShellWiz on this desktop and updates it whenever the code changes.
#
# Each change builds in the background. The running version stays until the new
# one is ready, and comes back if the new one crashes. Open apps are separate
# programs, so they are not affected. "Exit taskbar" or Ctrl+C ends it.
set -u
cd "$(dirname "$0")/.." || exit
command -v cargo >/dev/null || PATH="$HOME/.cargo/bin:$PATH"
target=${CARGO_TARGET_DIR:-target}
# The file name says which app a window belongs to, so it stays the same.
now=$target/live-run/now/shellwiz
new=$target/live-run/new/shellwiz
mkdir -p "${now%/*}" "${new%/*}"
shell=
hold=

say() { echo "$(date +%T) $*"; }
tell() {
    say "$*"
    if command -v notify-send >/dev/null; then
        notify-send --app-name ShellWiz "Live mode" "$*" || true
    fi
}
sources() {
    find src Cargo.toml Cargo.lock build.rs assets -type f -printf '%T@ %p\n' 2>/dev/null | sort | cksum
}
build() {
    local output
    if output=$(nice cargo build --locked --profile live --bin shellwiz --message-format short 2>&1); then
        cp "$target/live/shellwiz" "$new"
    else
        echo "$output"
        tell "The change does not build. $(grep -m 1 'error' <<<"$output")"
        return 1
    fi
}
running() { [ -n "$shell" ] && kill -0 "$shell" 2>/dev/null; }
# Only the shell itself starts with the pipe closed: an app opened from Start
# must not keep the panel hidden after live mode has ended.
start() {
    "$1" --live {hold}>&- &
    shell=$!
    for _ in {1..30}; do
        sleep 0.1
        running || return 1
    done
}
stop() {
    running || return 0
    "$now" --exit 2>/dev/null
    for _ in {1..30}; do
        running || return 0
        sleep 0.1
    done
    kill "$shell" 2>/dev/null
}
update() {
    local settings=
    xwininfo -root -tree 2>/dev/null | grep -Eq '"Settings": \("shellwiz"' && settings=1
    stop
    if start "$new"; then
        mv "$new" "$now"
        [ -n "$settings" ] && "$now" --settings
        say "Updated."
    else
        tell "The new version stopped at the start. Going back to the last one."
        [ -e "$now" ] && start "$now"
    fi
}

say "Building. The first time takes a few minutes."
seen=$(sources)
build || exit 1
mv "$new" "$now"
trap stop EXIT
trap 'exit 0' INT TERM HUP
# Keeps the desktop's own panel hidden between two versions.
exec {hold}> >(exec "$now" --panel-guard)
start "$now" || exit 1
say "Running. Save a file to update it."
while sleep 0.5; do
    if ! running; then
        wait "$shell" && exit 0
        tell "ShellWiz crashed. Starting it again."
        start "$now" || exit 1
    fi
    state=$(sources)
    [ "$state" = "$seen" ] && continue
    # Wait until an editor or a checkout has written everything.
    while sleep 0.5 && later=$(sources) && [ "$later" != "$state" ]; do state=$later; done
    seen=$state
    say "Building the change."
    build || continue
    if cmp -s "$new" "$now"; then say "Nothing changed."; else update; fi
done
