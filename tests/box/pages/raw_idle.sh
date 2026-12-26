# What the taskbar and the desktop do while nobody touches anything: processor
# time and wake-ups of each thread during 20 seconds. LIMIT=70. It also counts
# the pictures, and more than two in a second are too many.
export SHELLWIZ_FRAMES=8
# A finished build opens the guide at its first start, which costs more.
mkdir -p "$XDG_CONFIG_HOME/ShellWiz" && touch "$XDG_CONFIG_HOME/ShellWiz/welcomed"
window_manager
desktop
"$XT" move 700 300 sleep 25 still
python3 -I - <<'PY'
import glob, os, time
def look():
    found = {}
    for task in glob.glob('/proc/[0-9]*/task/*'):
        try:
            name = open(f'{task}/comm').read().strip()
            pid = task.split('/')[2]
            line = open(f'/proc/{pid}/cmdline', 'rb').read().split(b'\0')
            if not line[0].endswith(b'shellwiz'): continue
            spent = int(open(f'{task}/schedstat').read().split()[0])
            wakes = sum(int(l.split()[1]) for l in open(f'{task}/status') if 'ctxt_switches' in l)
        except OSError:
            continue
        found[(b' '.join(line[1:]).decode() or 'taskbar', name, task.split('/')[-1])] = (spent, wakes)
    return found
before = look(); time.sleep(20); after = look()
rows = [(now[0] - before.get(k, (0, 0))[0], now[1] - before.get(k, (0, 0))[1], k) for k, now in after.items()]
for spent, wakes, (what, name, _) in sorted(rows, reverse=True)[:16]:
    print(f'{spent / 2e8:6.3f} % {wakes / 20:7.1f} wakes/s  {what[:14]:14} {name}')
PY
python3 -I - "${XDG_STATE_HOME:-$HOME/.local/state}/ShellWiz/ShellWiz.log" <<'PY'
import re, sys
last = {}
for line in open(sys.argv[1]):
    found = re.search(r'\] (\w+): (\d+) pictures in (\d+) seconds. (.*)', line)
    if found: last[found[1]] = (int(found[2]) / int(found[3]), found[4])
for name, (rate, causes) in last.items():
    print('OK   ' if rate <= 2 else 'WRONG', f'{name}: {rate:.1f} pictures a second. {causes}')
PY
