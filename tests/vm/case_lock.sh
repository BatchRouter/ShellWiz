# The lock screen: a wrong password, a crash, the right password, and a screen
# that turns dark and locks on its own. The person is made up, and PAM checks
# the password as it does on every computer.
export PATH=$PATH:$T/bin
rm -f /etc/passwd /etc/shadow /etc/group /etc/gshadow
printf 'root:x:0:0::/root:/bin/sh\nada:x:1000:1000:Ada Lovelace,,,:/tmp/home:/bin/sh\n' >/etc/passwd
printf 'root:x:0:\nshadow:x:42:\nada:x:1000:\n' >/etc/group
printf 'root:*:20000::::::\nada:%s:20000::::::\n' "$(openssl passwd -6 -salt wizwizwiz 'abc 123')" >/etc/shadow
chown 0:42 /etc/shadow
chmod 640 /etc/shadow
cp "$root/packaging/linux/wiz-lock.pam" /etc/pam.d/wiz-lock
# The lock screen runs as that person, who may not read any password.
mkdir -p "$T/bin"
cat >"$T/bin/wiz-lock" <<LOCK
#!/bin/sh
exec setpriv --reuid=1000 --regid=1000 --clear-groups "$root/lock-screen/target/debug/wiz-lock" "\$@"
LOCK
chmod +x "$T/bin/wiz-lock"
"$windows" >"$T/windows.txt" 2>&1 &
for _ in $(seq 600); do grep -q "^DISPLAY=" "$T/windows.txt" && break; sleep .2; done
for name in WAYLAND_DISPLAY DISPLAY WIZ_WINDOWS; do
    export "$name=$(sed -n "s/^$name=//p" "$T/windows.txt")"
done
chmod 755 /run/user/0
chmod 777 "/run/user/0/$WAYLAND_DISPLAY"
desk() { python3 -I "$root/tests/box/desk.py" "$@"; }
# check WHAT STATE: whether the screen is locked is what the window manager says.
check() {
    if desk locked "$2"; then echo "OK: $1"; else echo "NOT OK: $1"; fi
}
xeyes &
sleep 6
ready app
desk ask '{"do":"lock"}'
check "the screen is locked" true
sleep 4
ready locked
wait_for() { for _ in $(seq 200); do [ -e "$T/$1" ] && return; sleep .2; done; }
wait_for typed-wrong
check "a wrong password does not open" true
pkill -9 -f target/debug/wiz-lock
sleep 1
check "a crash does not open" true
ready crashed
sleep 5
pgrep -f target/debug/wiz-lock >/dev/null && echo "OK: it is back" || echo "NOT OK: it is back"
ready back
wait_for typed-right
check "the right password opens" false
ready open
desk ask '{"do":"idle","dark":4,"lock":2}'
sleep 5
ready dark
sleep 4
check "the dark screen is locked" true
ready end
sleep 8
