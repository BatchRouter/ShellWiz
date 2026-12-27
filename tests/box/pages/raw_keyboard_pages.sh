# Every settings page with Tab and Shift+Tab, into one .walk file each. keys.txt
# has one line for each page. It takes long, so PART=2/8 does the second of
# eight parts. Run with LIMIT=1100.
window_manager
export PATH=$T/bin:$T/bin-apps:$T/bin-3:$T/bin-2:$PATH
: >"$CALLS"
python3 -I "$T/mock_base.py" "$CALLS" >"$T/mock.log" 2>&1 &
for _ in $(seq 50); do grep -q ready "$CALLS" && break; sleep .1; done
mkdir -p "$XDG_CONFIG_HOME/ShellWiz" && touch "$XDG_CONFIG_HOME/ShellWiz/welcomed"
source "$T/a11y.sh"
desktop
ids=$(cat "$S"/../../src/pages/*.rs "$S"/../../src/linux/pages/*.rs |
    awk '/const PAGE: .*Page = /{page=1} page && /^ *id: "/{split($0, part, "\""); print part[2]; page=0}' |
    awk -v part="${PART:-1/1}" '{split(part, p, "/")} NR % p[2] == p[1] % p[2]')
for page in $ids; do
    "$BIN" --settings "$page"; sleep 1.5; "$XT" still 3
    xprop -id "$(xprop -root _NET_ACTIVE_WINDOW | sed 's/.* //')" WM_NAME 2>/dev/null | grep -q Settings ||
        echo "NOT OK: $page: Settings opens without the keyboard" >>"$T/keys.txt"
    "$S/access.py" walk "$T" "$page" 150 >>"$T/keys.txt" 2>>"$T/access.err"
done
cat "$T/keys.txt"
grep -i panic "$T/shell.log"
