# Opens and closes Start three times and says how many pictures came late while
# it moved. Then nothing may move any more. LIMIT=90. The box draws with the
# processor, so late pictures here say little about a real display.
export SHELLWIZ_FRAMES=5
mkdir -p "$XDG_CONFIG_HOME/ShellWiz" && touch "$XDG_CONFIG_HOME/ShellWiz/welcomed"
window_manager
desktop
"$XT" move 700 300 sleep 12 still
for _ in 1 2 3; do
    "$BIN" --toggle && "$XT" sleep 1.2
    "$BIN" --toggle && "$XT" sleep 1.2
done
"$XT" sleep 14
python3 -I - "${XDG_STATE_HOME:-$HOME/.local/state}/ShellWiz/ShellWiz.log" <<'PY'
import re, sys
text = open(sys.argv[1]).read()
rows = re.findall(r'\] (\w+): \d+ pictures.*Moving: (\d+) pictures, (\d+) late, longest wait (\d+) ms', text)
for name, moved, late, longest in rows:
    print(f'{name}: {moved} pictures while moving, {late} late, longest wait {longest} ms')
# Nothing was touched in the last seconds, so nothing may move then.
last = [line for line in text.splitlines() if re.search(r'\] Taskbar: \d+ pictures', line)][-1]
print('OK   ' if 'Moving' not in last else 'WRONG', 'nothing moves at the end:', last.split('] ', 1)[1][:160])
PY
