# The Trash icon with its size, putting things back and emptying.
window_manager
trash=$XDG_DATA_HOME/Trash
mkdir -p "$HOME/Desktop" "$XDG_CONFIG_HOME" "$trash/files/Old photos" "$trash/info"
# thrown NAME PATH DAY BYTES: one thing in the made-up Trash.
thrown() {
    [ -d "$trash/files/$1" ] && head -c "$4" /dev/zero >"$trash/files/$1/a" || head -c "$4" /dev/zero >"$trash/files/$1"
    printf '[Trash Info]\nPath=%s\nDeletionDate=2026-01-%sT10:00:00\n' "$2" "$3" >"$trash/info/$1.trashinfo"
}
thrown "Old photos" "$HOME/Desktop/Old%20photos" 01 2400000
thrown draft.txt "$HOME/Desktop/draft.txt" 02 1200
thrown report.txt "$HOME/Desktop/report.txt" 03 800
echo "a newer one" >"$HOME/Desktop/report.txt"
picture() { "$XT" still shot "$T/trash-$1.png"; }
left() { echo "$1: desktop: $(ls "$HOME/Desktop" | tr '\n' ',') trash: $(ls "$trash/files" | tr '\n' ',') notes: $(ls "$trash/info" | wc -l)"; }
desktop
picture 0-start
"$XT" rclick 64 151 sleep 1.2; picture 1-menu
# The newest one, whose name is taken by now.
"$XT" click 140 ${LAST:-262} sleep 2; picture 2-restored; left restored
"$XT" rclick 64 151 sleep 1 move 120 ${LIST:-302} sleep 1.2; picture 3-list
"$XT" key Escape sleep .5 rclick 64 151 sleep 1 click 120 ${EMPTY:-222} sleep 1.2; picture 4-ask
"$XT" key Escape sleep 1; left "not emptied"
"$XT" rclick 64 151 sleep 1 click 120 ${EMPTY:-222} sleep 1.2 click ${YES:-595 488} sleep 2.5; picture 5-empty; left emptied
grep -i panic "$T/shell.log"
