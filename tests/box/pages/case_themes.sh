# Dark, light and by day, high contrast, a color of one's own and one from the
# picture. Prints what all Wiz apps read after each click.
look() { echo "$1: $(tr '\n' ' ' <"$XDG_CONFIG_HOME/shellwiz/look.txt" 2>/dev/null)$(cat "$XDG_CONFIG_HOME/shellwiz/theme.txt")"; }
search themes; shot 1-dark
at 512 215 .8; shot 2-light; look light
at 712 215 .8; shot 3-day; look "by day"
