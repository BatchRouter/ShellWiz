# The list, a drive in use, the question before erasing, a drive that was
# changed behind it, unlocking and the other changes.
control() { dbus-send --bus="$DBUS_SYSTEM_BUS_ADDRESS" --dest=org.freedesktop.UDisks2 --type=method_call --print-reply /org/freedesktop/UDisks2 org.mock.Control."$1" >/dev/null; sleep 2; }
down() { python3 -I "$T/scroll.py" $((WX + 600)) $((WY + 400)) "$1"; sleep 1; }
search disks; sleep 2; shot list
down 6; shot system
down 30; shot stick
at 460 337 2; shot in-use
at 407 245 1.5; shot erase-before
at 500 465; "$XT" type "Example Stick" sleep 1; shot erase-typed
at 347 517 3; shot erased
at 407 220 1.5; at 500 465; "$XT" type "Example Stick" sleep .5
control Swap; shot changed
at 340 399 1
down -40
at 305 232 2; shot checking
at 943 374 2; shot at-start
at 426 334 1; at 383 438 .5; "$XT" key Control_L+a type "Films" sleep 1; shot rename
"$XT" key Return sleep 2; shot renamed
down 12; shot locked
at 293 468 1.5; shot unlock
at 384 533 .5; "$XT" type "wrong" sleep .5 key Return sleep 2; shot refused
at 293 493 1; at 384 533 .5; "$XT" type "open sesame" sleep .5 key Return sleep 2; shot unlocked
