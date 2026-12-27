# Every settings page, in the look of LOOK. Part of screens.sh.
window_manager
export PATH=$T/bin:$T/bin-apps:$T/bin-3:$T/bin-2:$PATH
: >"$CALLS"
python3 -I "$T/mock_base.py" "$CALLS" >"$T/mock.log" 2>&1 &
for _ in $(seq 50); do grep -q ready "$CALLS" && break; sleep .1; done
mkdir -p "$XDG_CONFIG_HOME/ShellWiz" && touch "$XDG_CONFIG_HOME/ShellWiz/welcomed"
desktop
"$BIN" --settings about
# The ids come from the code, so a new page is checked without a change here.
ids=$(cat "$S"/../../src/pages/*.rs "$S"/../../src/linux/pages/*.rs |
    awk '/const PAGE: .*Page = /{page=1} page && /^ *id: "/{split($0, part, "\""); print part[2]; page=0}')
# shellcheck disable=SC2086
"$S/screens.py" pages home $(grep -vx -e home -e about <<<"$ids") about
grep -i panic "$T/shell.log"
