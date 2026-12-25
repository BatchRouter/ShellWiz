# The meters on the taskbar, what they cost, and the settings that turn them on.
window_manager
mkdir -p "$XDG_CONFIG_HOME/ShellWiz"
# The processor time of all our processes during 30 quiet seconds.
spent() {
    python3 -I - <<'PY'
import glob, os, time
def ticks():
    found = {}
    for stat in glob.glob('/proc/[0-9]*/stat'):
        try:
            name, rest = open(stat).read().split('(', 1)[1].rsplit(')', 1)
        except OSError:
            continue
        if name == 'shellwiz':
            fields = rest.split()
            pid = stat.split('/')[2]
            line = open(f'/proc/{pid}/cmdline', 'rb').read().split(b'\0')
            what = b' '.join(line[1:]).decode() or 'taskbar'
            found[pid] = (int(fields[11]) + int(fields[12]), what)
            # The thread that reads the meters, on its own.
            for task in glob.glob(f'/proc/{pid}/task/*'):
                if open(f'{task}/comm').read().strip() == 'meters':
                    spent = int(open(f'{task}/schedstat').read().split()[0])
                    found[f'{pid} reader'] = (spent * os.sysconf('SC_CLK_TCK') / 1e9, f'{what}, reader thread')
    return found
before = ticks(); time.sleep(30); after = ticks()
for pid, (now, what) in after.items():
    used = now - before.get(pid, (0, ''))[0]
    print(f'  {what}: {100 * used / os.sysconf("SC_CLK_TCK") / 30:.3f} % of one core')
PY
}
on() {
    printf '{"appearance":{"meter_processor":%s,"meter_memory":%s,"meter_graphics":%s,"meter_network":%s}}' \
        $1 $1 $1 $1 >"$XDG_CONFIG_HOME/ShellWiz/desktop.json"
}
for state in false true; do
    on $state
    desktop
    app=$!
    "$XT" move 700 300 sleep 35 still
    echo "meters $state:"; spent
    [ $state = true ] && "$XT" still shot "$T/meters-1-on.png"
    kill $app; wait $app 2>/dev/null
done
on true
desktop
"$XT" sleep 8 move ${METER:-1093} 875 sleep 3 shot "$T/meters-2-tooltip.png"
"$BIN" --settings taskbar
"$XT" sleep 4 move 720 450 wheel 12 sleep 2 still shot "$T/meters-3-settings.png"
"$XT" wheel 6 sleep 1 still shot "$T/meters-4-settings.png"
grep -i panic "$T/shell.log"
