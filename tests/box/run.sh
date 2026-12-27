#!/bin/bash
# Opens the desktop on a private screen, clicks through a case and saves pictures.
#
#   tests/box/run.sh <case> [display number]
#
# See README.md in this folder. Nothing inside can reach the real screen, the
# system services, the network or your files.
set -u
box=$(dirname "$(readlink -f "$0")")
root=$(dirname "$(dirname "$box")")
name=${1:?which case, for example sound}
display=${2:-41}
limit=${LIMIT:-90}
program=$(readlink -f "${SHELLWIZ:-$root/target/debug/shellwiz}")
[ -x "$program" ] || { echo "Build it first: cargo build" >&2; exit 1; }
[ -f "$box/pages/case_$name.sh" ] || [ -f "$box/pages/raw_$name.sh" ] || {
    echo "There is no case $name." >&2
    exit 1
}
for tool in bwrap Xwayland muffin xprop xrandr dbus-run-session; do
    command -v $tool >/dev/null || { echo "$tool is missing." >&2; exit 1; }
done
if [ -n "${LABWC_ROOT:-}" ]; then
    labwc=$LABWC_ROOT/usr/bin/labwc
    libraries=$LABWC_ROOT/usr/lib/$(uname -m)-linux-gnu
    config=$LABWC_ROOT/etc/xdg
else
    labwc=$(command -v labwc) || {
        echo "labwc is missing. Install it or set LABWC_ROOT to an unpacked copy." >&2
        exit 1
    }
    libraries= config=/etc/xdg
fi

# Without a graphics card everything is drawn by the processor.
if compgen -G '/dev/dri/renderD*' >/dev/null; then
    renderer=${WLR_RENDERER:-gles2}
else
    renderer=${WLR_RENDERER:-pixman}
fi
software= graphics=(--dev-bind-try /dev/dri /dev/dri)
[ "$renderer" != pixman ] || { software=1 graphics=(); }

out=${BOX_OUT:-$root/target/box}/$name
mkdir -p "$out"
out=$(readlink -f "$out")
find "$out" -mindepth 1 -delete
cp -r "$box/pages/." "$out/"
mkdir -p "$out/home" "$out/run"
chmod 700 "$out/run"

# The folder has the same name in every run, because pages show it.
timeout $((limit + 10)) bwrap --ro-bind / / --tmpfs /tmp \
    --ro-bind "$root" "$root" --ro-bind "$(dirname "$program")" "$(dirname "$program")" \
    ${LABWC_ROOT:+--ro-bind "$LABWC_ROOT" "$LABWC_ROOT"} --bind "$out" /tmp/box \
    --dev /dev ${graphics[@]+"${graphics[@]}"} --proc /proc --tmpfs /run --dir /tmp/.X11-unix \
    --unshare-pid --unshare-net --die-with-parent --clearenv \
    --setenv PATH "$PATH" --setenv LANG "${LANG:-C.UTF-8}" --setenv HOME "/tmp/box/home" \
    --setenv DBUS_SYSTEM_BUS_ADDRESS unix:path=/nonexistent \
    --setenv S "$box" --setenv T /tmp/box --setenv OUT /tmp/box --setenv PAGE "$name" \
    --setenv XT "$box/xt.py" --setenv BIN "$program" --setenv SCREEN "$display" \
    --setenv LOOK "${LOOK:-}" --setenv PART "${PART:-}" --setenv SIZE "${SIZE:-1440x900}" --setenv CALLS /tmp/box/calls \
    --setenv XDG_RUNTIME_DIR /tmp/box/run --setenv XDG_CONFIG_HOME "/tmp/box/home/.config" \
    --setenv XDG_CACHE_HOME "/tmp/box/home/.cache" --setenv XDG_DATA_HOME "/tmp/box/home/.local/share" \
    --setenv GTK_USE_PORTAL 0 --setenv NO_AT_BRIDGE 1 --setenv GIO_USE_VFS local \
    --setenv WLR_BACKENDS headless --setenv WLR_RENDERER "$renderer" \
    ${software:+--setenv LIBGL_ALWAYS_SOFTWARE 1} --setenv SOFTWARE "$software" --setenv XDG_CONFIG_DIRS "$config" \
    --setenv LD_LIBRARY_PATH "$libraries" --setenv LABWC_ROOT "${LABWC_ROOT:-}" -- \
    timeout "$limit" dbus-run-session --config-file="$box/bus.conf" -- \
    "$labwc" -s "$box/inside.sh" >"$out/labwc.log" 2>&1
[ $? = 124 ] && late=1
cat "$out/out.txt" 2>/dev/null
echo "Pictures and logs: $out"
[ -z "${late:-}" ] || { echo "NOT OK: stopped after $limit seconds. LIMIT=... gives it more." >&2; exit 1; }
