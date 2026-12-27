# The settings, a choice for a tablet button, the left hand and the area.
down() { python3 -I "$T/scroll.py" $((WX + 600)) $((WY + 400)) "$1"; sleep 1; }
get() { gsettings get org.cinnamon.desktop.peripherals."$1":/org/cinnamon/desktop/peripherals/"$2" "$3"; }
search tablet; sleep 2; shot top
at 942 203 1.5; shot left-handed
down 40; shot bottom
echo "left-handed: $(get tablet tablets/056a:0357/ left-handed)"
# A quarter of the tablet is left out at the left, and a button gets a job.
at 800 493 2; shot area
echo "area: $(get tablet tablets/056a:0357/ area)"
at 854 161 1; shot choices
at 854 291 2; shot button
echo "button: $(get tablet.pad-button tablets/056a:0357/buttonA/ action) $(get tablet.pad-button tablets/056a:0357/buttonA/ keybinding)"
