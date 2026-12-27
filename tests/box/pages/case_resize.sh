geo(){ echo "$1: $(xrandr | grep -o 'current [0-9]* x [0-9]*') bar: $(xwininfo -root -tree | grep -i 'shellwiz\|taskbar\|desktop' | grep -E '[0-9]{3,}x[0-9]+\+' | sed 's/ *0x[0-9a-f]* //' | cut -c1-110 | tr '\n' '|')"; }
geo start; xrandr -s 1280x720; sleep 3; geo small; $XT shot $T/resize-1.png; xrandr -s 1440x900; sleep 3; geo big; $XT shot $T/resize-2.png
