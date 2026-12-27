# The whole way of the background to the lock screen in our own window manager:
# a picture, a very bright one, none when that is turned off, and the lock.
size
windows=$S/../../window-manager/target/debug/wiz-windows
export PATH=$S/../../target/loginwiz/target/debug:$PATH
copy=$XDG_CACHE_HOME/loginwiz/ground
own=$XDG_CONFIG_HOME/ShellWiz/wallpaper.json
mkdir -p "${own%/*}" "$HOME/evening" "$HOME/snow" "$XDG_CONFIG_HOME/autostart"
# Programs of this computer that start with a desktop have no place here.
for file in /etc/xdg/autostart/*.desktop; do
    printf '[Desktop Entry]\nType=Application\nName=None\nHidden=true\n' >"$XDG_CONFIG_HOME/autostart/${file##*/}"
done
python3 -I - "$HOME" <<'P'
import struct, sys, zlib
def part(name, data):
    return struct.pack(">I", len(data)) + name + data + struct.pack(">I", zlib.crc32(name + data))
def write(path, color, wide=480, high=300):
    rows = b"".join(b"\0" + b"".join(bytes(color(x / wide, y / high)) for x in range(wide)) for y in range(high))
    with open(path, "wb") as file:
        file.write(b"\x89PNG\r\n\x1a\n" + part(b"IHDR", struct.pack(">IIBBBBB", wide, high, 8, 2, 0, 0, 0))
                   + part(b"IDAT", zlib.compress(rows)) + part(b"IEND", b""))
def evening(x, y):
    if (x - .75) ** 2 + (y - .45) ** 2 < .01:
        return 255, 240, 200
    return int(60 + 190 * y), int(40 + 80 * y), int(150 - 60 * y)
write(sys.argv[1] + "/evening/sky.png", evening)
write(sys.argv[1] + "/snow/snow.png", lambda x, y: (255, 255, 255))
P
chosen() { echo "{\"mode\": \"folder\", \"folder\": \"$HOME/$1\", \"lock\": $2}" >"$own"; }
state() { [ -e "$copy" ] && md5sum <"$copy" || echo none; }
# news OLD WHAT: whether the copy becomes another one within 15 seconds.
news() {
    for _ in $(seq 75); do [ "$(state)" != "$1" ] && break; sleep .2; done
    [ "$(state)" != "$1" ] && echo "OK: $2" || echo "NOT OK: $2"
}
is() { [ "$1" = "$2" ] && echo "OK: $3" || echo "NOT OK: $3: $1"; }
chosen evening true
env LD_LIBRARY_PATH="${LABWC_ROOT:+$LABWC_ROOT/usr/lib/$(uname -m)-linux-gnu}" "$windows" --window "$SIZE" -- \
    env -u LD_LIBRARY_PATH XDG_CURRENT_DESKTOP=Wiz:GNOME "$BIN" --session >"$T/windows.log" 2>&1 &
for _ in $(seq 100); do grep -q "^WIZ_WINDOWS=" "$T/windows.log" && break; sleep .1; done
WIZ_WINDOWS=$(sed -n "s/^WIZ_WINDOWS=//p" "$T/windows.log")
export WIZ_WINDOWS
news none "there is a copy of the background"
is "$(stat -c "%s %a" "$copy")" "15552 600" "it has the right length, and only this person can read it"
"$XT" sleep 1 shot "$T/lock-1-desktop.png"
evening=$(state)
chosen snow true
news "$evening" "it follows the background"
python3 -I "$S/desk.py" ask '{"do":"lock"}' >/dev/null
"$XT" sleep 2 shot "$T/lock-2-bright.png"
python3 -I "$S/desk.py" locked true && echo "OK: the screen is locked" || echo "NOT OK: the screen is locked"
snow=$(state)
chosen snow false
news "$snow" "it changes when that is turned off"
is "$(state)" none "and is gone then"
# The window manager starts a lock screen that ends again, with the new copy.
chosen evening true
news none "it comes back"
pkill -x wiz-lock
"$XT" sleep 3 shot "$T/lock-3-evening.png"
grep -i "panic\|picture" "$T/windows.log"
