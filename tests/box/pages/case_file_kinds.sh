search file_kinds; sleep 2.5; shot 1
# Search, choose a kind, and look at what can open it.
at 660 158 .3; "$XT" type png sleep 2; shot 2
at 480 239 2; shot 3
at 783 232 2; shot 4
cat $XDG_CONFIG_HOME/mimeapps.list
# Every kind of one app, after asking. The list below keeps its place.
at 895 232 1; shot 5
at 302 207 3; shot 6
cat $XDG_CONFIG_HOME/mimeapps.list | sed -n '1,8p'; grep -ci chrome $XDG_CONFIG_HOME/mimeapps.list
# The whole list again, scrolled far down.
at 600 385 .3; "$XT" key BackSpace key BackSpace key BackSpace sleep 1
python3 -I $T/scroll.py $((WX+600)) $((WY+500)) 40; sleep 2; shot 7
