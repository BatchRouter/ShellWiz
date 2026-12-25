# The page with the program's own log, and the text that is copied from it.
search problems
"$XT" sleep 1; shot 1-page
at 372 118 .5
python3 -I "$S/pages/clipboard.py" UTF8_STRING "$T/copied.txt"
shot 2-copied
echo "--- copied"
cat "$T/copied.txt"
echo
echo "--- private words left (none is right):"
# Only the lines with a word.
at 370 191 .4; "$XT" type "reach" sleep .8; shot 3-filtered
grep -ioE 'anna|192\.168|aa:bb|example\.org|Secret|Letter|Tax 2025|/home' "$T/copied.txt" | sort | uniq -c
