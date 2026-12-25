# A made-up log with things that must not leave the computer.
mkdir -p "$HOME/.local/state/ShellWiz"
cat >"$HOME/.local/state/ShellWiz/ShellWiz.log" <<'END'
10:00:00  [41] Starting Current
10:00:01  [41] Theme for other apps: /home/anna/.themes/My Secret is read only
10:00:02  [41] Could not reach 192.168.1.44 from aa:bb:cc:dd:ee:ff
10:00:03  [41] Sending to anna@example.org failed
10:00:04  [41] Opening "Letter to Bo" failed
10:00:05  [41] Startup/runtime panic: panicked at src/app/draw.rs:12:5:
index 3 out of range
10:00:06  [41] Still open: Tax 2025 - Editor
END
