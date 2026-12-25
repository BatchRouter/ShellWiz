# The sign-in screen as on a computer that starts with it: the real login
# service, the account it uses, a wrong password, the right one, the desktop,
# back again, and a sign-in screen that is broken.
source "$root/tests/vm/person.sh"
login=$root/target/loginwiz
service=$root/target/greetd
# What a package would install. The case itself is not allowed to change files
# of this computer, so all of this is gone at the end.
cp "$windows" "$login/target/debug/wiz-greeter" "$login/packaging/linux/wiz-sign-in" /usr/bin/
cp "$service"/usr/sbin/{greetd,agreety,seatd} /usr/sbin/
cp "$service"/etc/pam.d/greetd* /etc/pam.d/
mkdir -p /etc/greetd /run/user/{990,1000} /tmp/home
cp "$login/packaging/linux/greetd.toml" /etc/greetd/config.toml
echo '_greetd:x:990:990::/etc/greetd:/bin/false' >>/etc/passwd
echo '_greetd:x:990:' >>/etc/group
echo '_greetd:!:20000::::::' >>/etc/shadow
systemd-tmpfiles --create "$login/packaging/linux/wiz-greeter.tmpfiles"
chown 990:990 /run/user/990
chown 1000:1000 /run/user/1000 /tmp/home
chmod 700 /run/user/{990,1000}
# The part of logind that lets a program use the screen and the keyboard.
/usr/sbin/seatd >"$T/seatd.txt" 2>&1 &
for _ in $(seq 50); do [ -S /run/seatd.sock ] && break; sleep .1; done
chmod 666 /run/seatd.sock
cat >/etc/profile <<'PROFILE'
export PATH=/usr/local/bin:/usr/bin:/bin LANG=C.UTF-8 LIBSEAT_BACKEND=seatd XDG_RUNTIME_DIR=/run/user/$(id -u)
PROFILE
# A made-up journal, to see what is written there.
mkdir -p /run/systemd/journal
python3 -c 'import socket; socket.socket(socket.AF_UNIX).bind("/run/systemd/journal/stdout")'
: >"$T/journal.txt"
chmod 666 "$T/journal.txt"
cat >/usr/local/bin/systemd-cat <<'JOURNAL'
#!/bin/sh
echo "$1"
shift
exec "$@" >>/tmp/out/journal.txt 2>&1
JOURNAL
# The only desktop. It ends when it is told to.
rm -rf /usr/share/wayland-sessions /usr/share/xsessions
mkdir -p /usr/share/wayland-sessions
cat >/usr/share/wayland-sessions/small.desktop <<'DESKTOP'
[Desktop Entry]
Name=Small desktop
Exec=small-desktop "a word; and $HOME"
DesktopNames=Small;Wiz;
DESKTOP
cat >/usr/bin/small-desktop <<'DESKTOP'
#!/bin/sh
printf '%s\n' "$(id -un)" "$HOME" "$1" "$XDG_CURRENT_DESKTOP" >/tmp/home/session
exec wiz-windows -- small-app >/tmp/home/windows 2>&1
DESKTOP
cat >/usr/bin/small-app <<'APP'
#!/bin/sh
xeyes &
while [ ! -e /tmp/leave ]; do sleep .2; done
APP
chmod +x /usr/local/bin/systemd-cat /usr/bin/small-{desktop,app}

wait_for() { for _ in $(seq 200); do [ -e "$T/$1" ] && return; sleep .2; done; }
# runs PERSON PROGRAM STATE WHAT: whether it runs within 20 seconds.
runs() {
    local now
    for _ in $(seq 100); do
        now=false; pgrep -u "$1" -x "$2" >/dev/null && now=true
        [ $now = "$3" ] && break
        sleep .2
    done
    [ $now = "$3" ] && echo "OK: $4" || echo "NOT OK: $4"
}
is() { [ "$1" = "$2" ] && echo "OK: $3" || echo "NOT OK: $3: $1"; }
unset DISPLAY WAYLAND_DISPLAY WIZ_WINDOWS
# As systemd does it: when greetd ends, it starts again.
while :; do greetd; sleep 1; done >"$T/greetd.txt" 2>&1 &
runs _greetd wiz-greeter true "the sign-in screen starts"
sleep 6
ready sign-in
wait_for typed-wrong
[ -e /tmp/home/session ] && echo "NOT OK: a wrong password opens" || echo "OK: a wrong password does not open"
ready again
wait_for typed-right
runs ada wiz-windows true "the right password opens the desktop"
runs _greetd wiz-greeter false "the sign-in screen is gone"
is "$(cat /tmp/home/session)" $'ada\n/tmp/home\na word; and $HOME\nSmall:Wiz' "it is the desktop of that person"
sleep 5
ready desktop
sleep 3
touch /tmp/leave
runs _greetd wiz-greeter true "the sign-in screen comes back"
is "$(cat /var/lib/wiz-greeter/last.json)" '{"login":"ada","desktop":"wayland/small"}' "the last person is remembered"
sleep 5
ready back
sleep 3
# greetd still waits for the password when the screen breaks.
rm /tmp/leave
pkill -x wiz-greeter
sleep 6
ready broke-once
wait_for typed-again
runs ada wiz-windows true "after a crash the right password still opens the desktop"
sleep 2
touch /tmp/leave
runs _greetd wiz-greeter true "and the sign-in screen comes back again"
sleep 5
cp /bin/false /usr/bin/new && mv /usr/bin/new /usr/bin/wiz-greeter
pkill -x wiz-greeter
runs _greetd agreety true "a broken sign-in screen gives way to the plain one"
grep -q "times in a row" "$T/journal.txt" && echo "OK: the journal says why" || echo "NOT OK: the journal does not say why"
sleep 2
ready broken
wait_for typed-plain
runs ada sh true "and that one lets the person in"
cp /tmp/home/windows "$T/desktop.txt"
ready end
sleep 5
