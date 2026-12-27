# all pages that are only choices, one picture each
i=0; for p in mouse keyboard access power fonts multitasking privacy gestures; do i=$((i+1)); $BIN --settings $p; sleep 1.1; shot $i; done
