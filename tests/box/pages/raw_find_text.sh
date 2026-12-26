# The text inside files with the real gwz: the row at the end, the word in
# front, a folder that is not there, and what is said without pdftotext, and
# that closing the panel ends the
# program that searches. Needs gwz on the PATH.
command -v gwz >/dev/null || echo "WRONG gwz is not installed"
window_manager
picture() { "$XT" move 1100 200 still shot "$T/find_text-$1.png"; }
mkdir -p "$T/bin-find"; printf '#!/bin/sh\nexit 1\n' >"$T/bin-find/plocate"
chmod +x "$T/bin-find/plocate"; export PATH=$T/bin-find:$PATH
docs=$HOME/Documents; mkdir -p "$docs/node_modules" "$docs/.secret" "$HOME/Downloads" "$HOME/Desktop"
printf 'first line\n\tThe zebra crossing was painted again.\n' >"$docs/town notes.txt"
printf 'zebra in a hidden folder\n' >"$docs/.secret/a.txt"
printf 'zebra in a package\n' >"$docs/node_modules/a.txt"
printf 'a Zebra on the desktop\n' >"$HOME/Desktop/list.md"
python3 -I - "$HOME/Downloads" <<'PY'
import sys, zipfile
folder = sys.argv[1]
with zipfile.ZipFile(folder + "/letter.docx", "w", zipfile.ZIP_DEFLATED) as z:
    z.writestr("word/document.xml", "<w:document><w:p><w:t>Dear zoo, the zebra &amp; the foal are well.</w:t></w:p></w:document>")
stream = b"BT /F1 12 Tf 72 720 Td (A zebra in a portable document) Tj ET"
objects = [b"<</Type/Catalog/Pages 2 0 R>>", b"<</Type/Pages/Kids[3 0 R]/Count 1>>",
           b"<</Type/Page/Parent 2 0 R/MediaBox[0 0 612 792]/Contents 4 0 R/Resources<</Font<</F1 5 0 R>>>>>>",
           b"<</Length %d>>stream\n%s\nendstream" % (len(stream), stream),
           b"<</Type/Font/Subtype/Type1/BaseFont/Helvetica>>"]
out, places = b"%PDF-1.4\n", []
for number, body in enumerate(objects, 1):
    places.append(len(out))
    out += b"%d 0 obj%s endobj\n" % (number, body)
table = len(out)
out += b"xref\n0 6\n0000000000 65535 f \n" + b"".join(b"%010d 00000 n \n" % p for p in places)
out += b"trailer<</Size 6/Root 1 0 R>>\nstartxref\n%d\n%%%%EOF\n" % table
open(folder + "/map.pdf", "wb").write(out)
PY
desktop
open() { "$XT" click 514 875 sleep .5 type "$1" sleep "${2:-1.5}"; }
close() { "$XT" key Escape sleep .3 key Escape sleep .6; }
open zebra; picture row; close
open "in: zebra" 2.5; picture found; close
open "in Nowhere: zebra"; picture nowhere; close
open "in: walrus"; picture none; close
# As on a system without pdftotext: only gwz is on the path of the desktop.
mkdir -p "$T/bin-nopdf"; ln -s "$(command -v gwz)" "$T/bin-nopdf/gwz"
kill %% 2>/dev/null; "$XT" sleep .5
PATH=$T/bin-nopdf "$BIN" >>"$T/shell.log" 2>&1 & "$XT" sleep 4 still
open "in: zebra" 2.5; picture nopdf; close
# A program that never ends stands in, to see that it is ended.
printf '#!/bin/sh\necho $$ >>%s\nexec sleep 40\n' "$T/gwz.pids" >"$T/bin-find/gwz"
chmod +x "$T/bin-find/gwz"
# The desktop finds programs with the PATH it was started with.
kill %% 2>/dev/null; "$XT" sleep .5; desktop
running() { kill -0 "$(tail -1 "$T/gwz.pids")" 2>/dev/null; }
ended() { if running; then echo "WRONG still running after $1"; else echo "OK ended after $1"; fi; }
open "in: zebra"; picture searching
running && echo "OK it is searching" || echo "WRONG nothing is searching"
"$XT" click 514 875 sleep 1; ended "closing the panel"
open "in: zebra"; "$XT" type s sleep .1; "$XT" key Escape sleep 1; ended "clearing the text"
close
echo "started: $(wc -l <"$T/gwz.pids")"
grep -i panic "$T/shell.log"
