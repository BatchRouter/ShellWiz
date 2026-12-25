search disks; sleep 2; shot 1
down() { python3 -I "$T/scroll.py" $((WX + 600)) $((WY + 400)) "$1"; sleep 1; }
down 30; shot stick
at 460 337 2; shot busy
at 415 220 1; shot erase
