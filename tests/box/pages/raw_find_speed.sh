# The time from a key to the shown name with a million names in the index. The
# index lives in the box's own memory and is gone with it. Run with LIMIT=170.
window_manager
export XDG_STATE_HOME=/tmp/speed; state=/tmp/speed/findwiz
mkdir -p /tmp/speed/files; touch "/tmp/speed/files/xylophone ledger.txt"
mkdir -p "$T/bin-find"; printf '#!/bin/sh\nexit 1\n' >"$T/bin-find/plocate"
chmod +x "$T/bin-find/plocate"; export PATH=$T/bin-find:$PATH
srw index /tmp/speed/files
python3 -I "$T/find_speed.py" million "$state/index.sqlite3"
du -sh $state; srw status
# The tool alone: a rare name, a common one, and two letters.
for word in xylophone report qz; do
    python3 -I - "$word" <<'PY'
import subprocess, sys, time
times = []
for _ in range(5):
    start = time.monotonic()
    out = subprocess.run(["srw", "--json", "search", "--limit", "12", "--", sys.argv[1]],
                         capture_output=True).stdout
    times.append((time.monotonic() - start) * 1000)
print(f"srw {sys.argv[1]}: {sorted(times)[2]:.0f} ms median")
PY
done
desktop
# A finished build greets a new person with a window.
"$XT" sleep 4
xwininfo -name Settings >/dev/null 2>&1 && "$XT" click 1192 102 sleep 1.5
"$XT" click 514 875 sleep .5 type xylophone sleep 2 move 1100 200 still shot "$T/find_speed-shown.png"
echo "with animations"; python3 -I "$T/find_speed.py" measure 480 380 220 34 8
gsettings set org.cinnamon.desktop.interface enable-animations false; "$XT" sleep 1.5 still
echo "without animations"; python3 -I "$T/find_speed.py" measure 480 380 220 34 8
grep -i panic "$T/shell.log"
