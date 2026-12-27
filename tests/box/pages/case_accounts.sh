: > $T/refuse; sleep 3; search accounts; sleep 1
scroll(){ $T/scroll.py $((WX+600)) $((WY+400)) $1; }
case $STEP in
 password)
  at 328 282 .6
  pw(){ at 830 282 .3; $XT key Control_L+a type "$1" key Tab type "$2" key Tab type "$2" sleep .4; }
  pw wrongguess1 brandnewpass9; $XT key Return sleep 2; shot 3     # wrong current password
  at 328 307 .6; pw oldsecret1 short; $XT key Return sleep 1.5; shot 4
  at 328 307 .6; pw oldsecret1 brandnewpass9; $XT key Return sleep 1.5; shot 5
  ;;
 manage)
  at 914 520 .8; scroll 4; shot 6                  # manage the other account
  ;;
 remove)
  at 914 520 .8; scroll 4; at 342 485 .8; scroll 2; shot 8     # ask first, keeping files
  at 943 342 .6; shot 12; at 360 408 2; shot 13
  ;;
 reset)
  at 914 520 .8; scroll 4; at 342 405 .8; shot 9
  at 820 447 .3; $XT key Control_L+a type theirnewpass7 key Tab type theirnewpass7 key Return sleep 1.5; shot 10
  ;;
 groups)
  at 914 520 .8; scroll 4; at 328 445 .8; scroll 3; shot 11
  at 943 350 1.5; shot 19
  echo pkexec > $T/refuse; at 943 390 1.5; shot 14
  ;;
 picture)
  at 918 242 1.5; shot 18                          # a picture from a file
  ;;
 refuse)
  at 844 201 .5; $XT key Control_L+a type Refused key Return sleep 1.5; shot 15
  ;;
 add)
  scroll 20; at 320 510 .8; scroll 20; shot 7
  at 400 330 .3; $XT type Anna key space type Test sleep .6; shot 16; at 311 510 2; shot 17
  ;;
 *) shot 1;;
esac
