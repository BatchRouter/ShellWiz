scroll(){ python3 -I $T/scroll.py $((WX+600)) $((WY+400)) $1; }
i=0; for p in notifications shell; do i=$((i+1)); $BIN --settings $p; sleep 1.1; scroll 60; sleep .3; shot $((i+4)); done
