# What the taskbar and the desktop do while nobody touches anything: processor
# time and wake-ups of each thread during 20 seconds. LIMIT=70.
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
