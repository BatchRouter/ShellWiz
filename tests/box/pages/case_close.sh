alive(){ pgrep -x shellwiz >/dev/null && echo "$1 alive $(ps -o stat=,pcpu= -p $(pgrep -x shellwiz | head -1))" || echo "$1 GONE"; }
alive start; at 973 26 1; alive closed; shot 1
$XT click 493 876 sleep 1 shot $T/close-2.png; alive clicked
xwininfo -root -tree | grep -i 'settings\|taskbar'
