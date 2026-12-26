# Takes long: LIMIT=200.
# The look, the groups, a list of 100,000, the question, the bar and the way back.
wheel() { python3 -I "$T/scroll.py" $((WX + 600)) $((WY + 400)) "$1"; sleep .8; }
search storage; sleep 1; wheel 20; shot 1-before
