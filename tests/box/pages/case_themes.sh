# Dark, light and by day, high contrast, a color of one's own and one from the
# picture. Prints what all Wiz apps read after each click.
look() { echo "$1: $(tr '\n' ' ' <"$XDG_CONFIG_HOME/shellwiz/look.txt" 2>/dev/null)$(cat "$XDG_CONFIG_HOME/shellwiz/theme.txt")"; }
search themes; shot 1-dark
at 512 215 .8; shot 2-light; look light
at 712 215 .8; shot 3-day; look "by day"
at 512 215 .8; at 512 405 .8; shot 4-contrast; look "light and contrast"
at 320 405 .8
"$XT" move 820 450 wheel 6 sleep .5 still; shot 5-colors
at 730 267 .8; shot 6-own; look "own color"
at 923 267 .3; "$XT" key Control_L+a type "#ff8800" key Return sleep .8; shot 7-typed; look "typed"
at 947 307 1.5; shot 8-from-picture; look "from the picture"
at 947 307 1.5; look "no longer from it"
"$XT" move 820 450 wheel 4 sleep .5 still; shot 9-see-through
