# Saved looks: save the present one, change much and save that, go from one to
# the other, take it back, rename, send as a file and load it again. Prints what
# the taskbar and the other apps read. Run with LIMIT=110.
kept=$XDG_CONFIG_HOME/ShellWiz
state() {
    "$XT" sleep 1.2
    python3 -I - "$1" "$kept" "$XDG_CONFIG_HOME/shellwiz" <<'END'
import json, os, subprocess, sys
name, ours, shared = sys.argv[1:]
def text(path): return open(path).read().split() if os.path.exists(path) else []
look = json.load(open(ours + "/desktop.json"))["appearance"] if os.path.exists(ours + "/desktop.json") else {}
picture = subprocess.run(["gsettings", "get", "org.cinnamon.desktop.background", "picture-uri"], capture_output=True, text=True).stdout
print(f"{name}: {look.get('brightness')} {look.get('bar_position')} {look.get('bar_shape')}",
      *text(shared + "/look.txt"), *text(shared + "/theme.txt"), picture.strip().split("/")[-1].strip("'"))
looks = json.load(open(ours + "/looks.json"))["looks"] if os.path.exists(ours + "/looks.json") else []
print("   saved:", [look["name"] for look in looks])
END
}
search themes; shot 01-none
at 330 192 1; shot 02-first; state "saved the first"
# Light, another picture, and a floating taskbar at the left. The last two come
# from elsewhere, so the page has to notice them when it is shown again.
at 485 480 1.2
python3 -I - "$kept/desktop.json" <<'END'
import json, sys
all = json.load(open(sys.argv[1]))
all["appearance"].update(bar_position="Left", bar_shape="Floating")
json.dump(all, open(sys.argv[1], "w"))
END
gsettings set org.cinnamon.desktop.background picture-uri "file://$HOME/Pictures/sunset.png"
search display; search themes; "$XT" sleep 1; shot 03-changed
at 315 309 1; shot 04-second; state "saved the second"
at 620 309 .3; "$XT" key Control_L+a type "Sunset" key Return; state "renamed"
at 320 210 1.5; shot 05-back-to-first; state "chose the first"
at 460 342 1.5; state "undone"
echo "$HOME/sent.look" >"$T/answer"
at 795 309 2.5; python3 -I -c 'import json, sys
all = json.load(open(sys.argv[1])); print("sent:", {key: str(value)[:24] for key, value in all.items() if key != "options"})
print("names a place:", "/tmp" in open(sys.argv[1]).read())' "$HOME/sent.look"
at 905 309 1; shot 06-removed; state "removed"
at 565 309 1.5; shot 07-there-again; state "there again"
at 330 342 3; shot 08-loaded; state "loaded"
ls "$HOME/Pictures"
echo '{"version":1,"options":{"own_picture":true},"picture":"L2V0Yy9wYXNzd2Q="}' >"$HOME/bad.look"
echo "$HOME/bad.look" >"$T/answer"
at 330 342 1.5; shot 09-broken; state "broken"
