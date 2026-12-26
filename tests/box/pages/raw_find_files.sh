# Search for files with a made-up srw, so that nothing is registered for real:
# no row for two letters, nothing done before the click, the list, what is
# started afterwards, a system without PDF text, and "Not now".
window_manager
picture() { "$XT" move 1100 200 still shot "$T/find_files-$1.png"; }
: >"$CALLS"
mkdir -p "$T/bin-find" "$HOME/Documents/Plans" "$HOME/Downloads"
printf '#!/bin/sh\nexit 1\n' >"$T/bin-find/plocate"
cat >"$T/bin-find/srw" <<SRW
#!/bin/sh
echo "srw \$*" >>$CALLS
case "\$*" in
"--json status")
    n=0; [ -e $T/listed ] && n=1
    b=false; [ -e $T/watching ] && b=true
    echo "{\"roots\":\$n,\"indexed_roots\":\$n,\"entries\":\$n,\"background_running\":\$b}" ;;
"--json roots suggested") echo '{"roots":[{"path":"$HOME/Documents"},{"path":"$HOME"}]}' ;;
"--json search"*)
    if [ -e $T/listed ]; then
        echo '{"results":[{"kind":"file","path":"$HOME/Documents/quarterly budget.txt"}]}'
    else echo '{"results":[]}'; fi ;;
"index "*) touch $T/listed ;;
"--json startup enable") echo '{"enabled":true}' ;;
background) touch $T/watching; exec sleep 60 ;;
esac
SRW
chmod +x "$T/bin-find/plocate" "$T/bin-find/srw"; export PATH=$T/bin-find:$PATH
touch "$HOME/Documents/quarterly budget.txt"
rules=$HOME/.config/ShellWiz/search-rules.json
desktop
open() { "$XT" click 514 875 sleep .5 type "$1" sleep 1.5; }
close() { "$XT" key Escape sleep .3 key Escape sleep .6; }
started() { grep -cE "^srw (--json startup|background|index)" "$CALLS"; }
open zz; picture short; close
open budget; picture offer; close
open budget; "$XT" key Down key Right sleep .8; picture actions
[ "$(started)" = 0 ] && echo "OK nothing is started before a choice" || echo "WRONG something was started"
"$XT" key Down key Return sleep 1; picture turned-down; close
open budget; picture hidden; close
echo "rules: $(cat "$rules" 2>/dev/null)"
[ "$(started)" = 0 ] && echo "OK turning it down starts nothing" || echo "WRONG something was started"
# As if it had never been turned down.
rm -f "$rules"; kill %% 2>/dev/null; "$XT" sleep .5; desktop
open budget; "$XT" click ${OFFER:-514 524} sleep 2; picture made; close
echo "calls after the click:"; grep -E "^srw (--json startup|background|index)" "$CALLS"
grep -i panic "$T/shell.log"
