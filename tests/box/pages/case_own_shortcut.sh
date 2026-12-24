# An own shortcut that starts one of our actions.
scroll() { python3 -I "$T/scroll.py" $((WX + 600)) $((WY + 400)) "$1"; }
search shortcuts; sleep 1
scroll 60; at 317 478 .6; scroll 20
at 425 358 .6; shot actions
at 285 436 .6; shot chosen
at 285 478 1.5; shot saved
