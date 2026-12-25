scroll() { python3 -I "$T/scroll.py" $((WX + 700)) $((WY + 400)) "$1"; sleep .8; }
search sources; sleep 1.5; shot 1-list
at 943 213 2.5; shot 2-off; files
at 486 140 2.5; shot 3-undone; files
at 889 529 3; scroll 10; shot 4-mirrors
scroll 30; shot 5-add
at 544 613 .5; $XT type "deb https://gone.example.org/apt base main" sleep .5
at 890 613 1; scroll 30; shot 6-key-needed
at 325 613 1.5; shot 6b-key-chosen
at 890 548 4; scroll 30; shot 7-refused-source; files
at 849 390 1; shot 8-remove
echo pkexec > "$T/refuse"
at 943 390 1.5; scroll -40; shot 9-password; files
