# Takes long: LIMIT=200.
# The answer is awaited with Settings closed, then a failure, then the mouse
# buttons with each answer, and last a question that opens in a page.
now() { echo "$1: left-handed=$(gsettings get org.cinnamon.desktop.peripherals.mouse left-handed)"; }
search network; sleep 1.5
at 943 159 1.5; shot 1-wifi-asks
at 973 26 17                                   # close, and let the time pass
"$BIN" --settings network; sleep 2.5; shot 2-wifi-came-back
at 943 203 1.5; shot 3-airplane-asks
at 483 399 2; shot 4-airplane-stuck            # go back, which fails
"$XT" key Escape sleep .3
"$BIN" --settings mouse; sleep 1.5
# The dialog with the failure is closed with its button.
at 364 381 .8
right() { at 860 382 .8; at 860 461 1.2; }
right; now changed; shot 5-mouse-asks
sleep 16; now "after 16 seconds"; "$XT" sleep 1 still; shot 6-mouse-came-back
right; at 483 399 1.5; now "go back"
right; at 370 399 17; now "kept"; shot 7-mouse-kept
# A question in a page, with and without animations.
wheel() { python3 -I "$T/scroll.py" $((WX + 600)) $((WY + 400)) "$1"; sleep .8; }
wheel 40; shot 8-end
film() { "$(dirname "$XT")/film.py" "$T/keep-$1.png" 1.2 $((WX + 230)) $((WY + 320)) 740 340 & filming=$!; sleep .3; }
film opens; at 330 632 .2; wait $filming; shot 9-question
gsettings set org.cinnamon.desktop.interface enable-animations false; sleep 2
"$BIN" --settings network; sleep 1; "$BIN" --settings mouse; sleep 1.5; wheel 40
film off; at 330 632 .2; wait $filming; shot 10-question-off
