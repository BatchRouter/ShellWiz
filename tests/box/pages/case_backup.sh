printf '2026-11-02_09-15-00 Before the new driver\n2026-12-01_18-40-00 \n' > $T/backup.rows
scroll(){ python3 -I $T/scroll.py $((WX+600)) $((WY+400)) $1; }
search backup; sleep 1.5; shot 1
case "$(cat $T/backup.case 2>/dev/null)" in
change) at 335 199 1.5; shot 2; at 631 159 1.5; shot 3; at 919 284 1; shot 4; at 311 ${OK:-341} 1.5; shot 6 ;;
refused) touch $T/admin.refused; at 631 159 1.5; shot 5 ;;
esac
