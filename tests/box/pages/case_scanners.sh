# Scanners, with the real program and its pretend device: looking first, the
# frame, progress, a saved picture, cancel, a PDF of two pages, the paper feeder
# and another folder.
wheel() { "$XT" move $((WX + 600)) $((WY + 400)) wheel "$1" sleep .8; }
files() {
    find "$HOME/Pictures/Scans" "$HOME/Documents/Letters" -type f 2>/dev/null | sort |
        while read -r made; do echo "$1: $(stat -c%s "$made") bytes, $(file -b "$made" | cut -c1-60), $made"; done
    echo "$1: drafts left: $(find "$HOME/.cache/ShellWiz" -name '*.png' 2>/dev/null | wc -l)"
}
search scanners; "$XT" shot "$T/$PAGE-0-looking.png"; sleep 6; shot 1-page
# The window takes the whole screen, so that all of the page is seen.
"$XT" click $((WX + 933)) $((WY + 26)) sleep 1.5
press() { "$XT" click "$1" "$2" sleep "${3:-.6}"; }
see() { "$XT" move 1900 1200 still 2 shot "$T/$PAGE-$1.png"; }
press 390 552 1; see 2-looked
sleep 3; "$XT" drag 420 720 620 900 sleep .8; see 3-framed
press 284 552 1.5; "$XT" shot "$T/$PAGE-4-scanning.png"
sleep 9; see 5-saved; files scan
press 284 552 1.5; press 324 610 2; see 6-cancelled; files cancel
press 1772 462; press 1696 542; see 7-pdf
press 410 552 9; see 8-one-page
press 402 590 9; see 9-two-pages
press 284 590 2; see 10-finished; files pdf
pdf=$(ls "$HOME"/Pictures/Scans/*.pdf); echo "pdf: $(grep -a -o '/Count [0-9]*' "$pdf") $(grep -a -o 'MediaBox \[[^]]*\]' "$pdf" | head -1)"
press 1772 382; see 11-sharpness; press 1772 424
press 1772 302; press 1732 382 2; see 12-feeder
press 284 552 4; "$XT" shot "$T/$PAGE-13-sheets.png"
sleep 34; see 14-all-sheets; files feeder
press 1834 506 1.5; see 15-other-folder
# The cover is open, and then there is no scanner at all.
sed -i 's/^read-delay true/read-status-code "SANE_STATUS_COVER_OPEN"/' "$T/sane/test.conf"
press 284 552 4; see 16-cover-open; files error
: > "$T/sane/dll.conf"
press 302 198 3; see 17-no-scanner
