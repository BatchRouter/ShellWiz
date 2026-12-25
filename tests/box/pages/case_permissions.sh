# What each app may use, changes through the store and the tool, and a refusal.
wheel() { python3 -I "$T/scroll.py" $((WX + 600)) $((WY + 400)) $1; sleep 1; }
search permissions; sleep 2.5; shot normal
at 943 307 1.5; at 943 437 2; at 943 532 2; shot changed
wheel 40; shot rest
# The store says no, then the tool does.
at 943 538 2; wheel -60; shot refused
wheel 60; at 943 583 2; shot bottom; wheel -60; shot refused-tool
