# The devices, a broken file that is refused, a good one that is added, and one
# profile taken away.
search color; sleep 2; shot list
echo "$T/Broken.icc" >"$T/picked"
at 300 456 2; shot refused
echo "$T/Studio.icc" >"$T/picked"
at 300 484 3; shot added
at 901 416 2; shot taken-away
