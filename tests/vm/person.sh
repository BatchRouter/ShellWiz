# A made-up person whose password PAM checks as it does on every computer, and
# what the cases about the lock screen share.
export PATH=$PATH:$T/bin
rm -f /etc/passwd /etc/shadow /etc/group /etc/gshadow
printf 'root:x:0:0::/root:/bin/sh\nada:x:1000:1000:Ada Lovelace,,,:/tmp/home:/bin/sh\n' >/etc/passwd
printf 'root:x:0:\nshadow:x:42:\nada:x:1000:\n' >/etc/group
printf 'root:*:20000::::::\nada:%s:20000::::::\n' "$(openssl passwd -6 -salt wizwizwiz 'abc 123')" >/etc/shadow
chown 0:42 /etc/shadow
chmod 640 /etc/shadow
cp "$root/target/loginwiz/packaging/linux/wiz-lock.pam" /etc/pam.d/wiz-lock
# The lock screen runs as that person, who may not read any password.
mkdir -p "$T/bin"
cat >"$T/bin/wiz-lock" <<LOCK
#!/bin/sh
exec setpriv --reuid=1000 --regid=1000 --clear-groups "$root/target/loginwiz/target/debug/wiz-lock" "\$@"
LOCK
chmod +x "$T/bin/wiz-lock"
desk() { python3 -I "$root/tests/box/desk.py" "$@"; }
# check WHAT STATE: whether the screen is locked is what the window manager says.
check() {
    if desk locked "$2"; then echo "OK: $1"; else echo "NOT OK: $1"; fi
}
# Starts the window manager.
begin() {
    rm -f "$T/windows.txt"
    "$windows" >"$T/windows.txt" 2>&1 &
    for _ in $(seq 600); do grep -qs "^DISPLAY=" "$T/windows.txt" && break; sleep .2; done
    for name in WAYLAND_DISPLAY DISPLAY WIZ_WINDOWS; do
        export "$name=$(sed -n "s/^$name=//p" "$T/windows.txt")"
    done
    chmod 755 /run/user/0
    chmod 777 "/run/user/0/$WAYLAND_DISPLAY"
}
