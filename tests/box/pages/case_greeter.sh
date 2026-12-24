wheel(){ python3 -I $T/scroll.py $((WX+600)) $((WY+400)) $1; }
files(){ for f in /tmp/greeter-root/etc/lightdm/*.conf; do [ -f $f ] && { echo "== ${f##*/} $(stat -c %a $f)"; cat $f; }; done >> $CALLS; }
press(){ $XT move $((WX+$1)) $((WY+$2)) sleep .3; at $1 $2 ${3:-.8}; }
search greeter; sleep 1.5; shot 1
[ -n "$MISSING" ] && return
H=$(xwininfo -name Settings | awk '/Height:/{print $2}')
if [ -z "$STEP" ]; then wheel 30; press 324 $((H-111)); wheel 30; shot 2; wheel -5; shot 3; return; fi
at 820 164 1.2                                     # choose a picture
at 850 427 .8                                      # who signs in
at 850 ${NAME:-500} .8
at 281 $((H-103)) 2; shot 4; files                 # save
echo pkexec > $T/refuse
at 943 259 .8; at 281 $((H-103)) 2; shot 5; files  # a change, and the password refused
