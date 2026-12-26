# A real keyring of the box's own, with made-up entries. It never sees the one
# of the person: the box has its own home, runtime folder and session bus.
export SHELLWIZ_PASSWD=$T/bin-2/passwd
printf 'box' | gnome-keyring-daemon --unlock --components=secrets >>"$T/keyring.log" 2>&1
python3 -I "$T/fill_keyring.py" fill >>"$T/keyring.log" 2>&1
