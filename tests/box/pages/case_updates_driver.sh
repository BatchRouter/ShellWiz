# An added driver, and the way back to the one of the system.
scroll(){ python3 -I "$T/scroll.py" $((WX+600)) $((WY+400)) "$1"; sleep .8; }
search updates; sleep 1.5; scroll 30; shot 1-drivers
at 898 182 2.5; shot 2-question
at 402 344 1.5; shot 3-cancelled
at 900 433 2.5; at 296 346 3; shot 4-done
