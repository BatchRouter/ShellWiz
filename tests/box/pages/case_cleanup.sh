# Takes long: LIMIT=200. The window is made as large as the screen first.
# The look, the groups, a list of 100,000, the question, the bar and the way back.
wheel() { python3 -I "$T/scroll.py" 1000 700 "$1"; sleep .8; }
search storage; sleep 1; at 933 26 1.5; WX=0 WY=0
wheel 20; shot 1-before
at 372 399 8; shot 2-groups
at 1748 379 2; shot 3-list
at 1748 379 1
at 298 682 1.5; shot 4-question
"$XT" click 340 707 sleep .5 shot "$T/$PAGE-5-bar.png"
"$XT" sleep 12; shot 6-done
at 430 603 2; shot 7-kept-files
at 430 603 1
at 596 603 1.5; shot 8-free-question
at 896 603 .8
at 304 603 15; shot 9-back
echo "thumbnails back: $(find "$HOME/.cache/thumbnails" -name '*.png' | wc -l)"
