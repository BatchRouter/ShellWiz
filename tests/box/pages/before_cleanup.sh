# Made-up temporary files in the made-up home folder, old enough to be offered.
if [[ $HOME != /tmp/box/home ]]; then
    echo "THIS IS NOT THE MADE-UP HOME FOLDER. STOPPED."
    kill $(jobs -p) "$LABWC_PID" 2>/dev/null
    exit 1
fi
python3 -I - "$HOME" <<'PY'
import os, sys, time
home = sys.argv[1]
def put(path, size, days=40):
    path = os.path.join(home, path)
    os.makedirs(os.path.dirname(path), exist_ok=True)
    with open(path, "wb") as file:
        file.truncate(size)
    then = time.time() - days * 86400
    os.utime(path, (then, then))
for n in range(100000):
    put(f".cache/thumbnails/large/{n:032x}.png", 900 + n % 700)
put(".cache/thumbnails/large/new.png", 5000, 1)
for n in range(40):
    put(f".cache/mozilla/firefox/made.default/cache2/entries/{n:040X}", 250000 + n * 9000)
    put(f".config/chromium/Default/Code Cache/js/{n:016x}_0", 40000 + n * 800)
put(".config/chromium/Default/Cookies", 9000)
for n in range(12):
    put(f".cache/fontconfig/{n:02}-le64.cache-7", 80000 + n * 100)
    put(f".cache/pip/http/{n:x}/wheel-{n}", 3000000 + n * 70000)
put(".local/state/example/example.log.1", 700000)
put(".local/state/example/example.log", 1000, 2)
for name, size in [("Holiday film.mp4", 48000000), ("Old report.odt", 90000)]:
    put(".local/share/Trash/files/" + name, size)
    info = os.path.join(home, ".local/share/Trash/info", name + ".trashinfo")
    os.makedirs(os.path.dirname(info), exist_ok=True)
    was = os.path.join(home, "Documents", name).replace(" ", "%20")
    with open(info, "w") as file:
        file.write(f"[Trash Info]\nPath={was}\nDeletionDate=2020-03-01T10:00:00\n")
PY
