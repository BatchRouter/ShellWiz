sleep 2; search currency; sleep 1; shot 1
[ -n "$MISSING" ] && return
if [ "$STEP" = more ]; then
  scroll(){ $T/scroll.py $((WX+600)) $((WY+400)) $1; }
  at 324 384 .6; at 880 424 .6; shot 5; at 796 503 1.5; shot 6
  cp $HOME/.xsessionrc $T/language.more; grep -E "LC_(TIME|NUMERIC)|LANG=" $T/language.more >> $CALLS; return
fi
at 880 159 .6; at 796 238 1.5; shot 2              # display language: Australian English
cat $HOME/.xsessionrc $HOME/.dmrc > $T/language.files; cp $HOME/.pam_environment $T/language.pam
at 910 492 1.5; shot 3                             # use it for the whole computer
at 880 159 .6; at 792 318 1.5; shot 4             # a refused change
