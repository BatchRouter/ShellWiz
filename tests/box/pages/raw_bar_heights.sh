# The three heights of the taskbar, each with a panel and with previews open.
window_manager
picture() { "$XT" still shot "$T/bar_heights-$1.png"; }
mkdir -p "$XDG_CONFIG_HOME/ShellWiz"
python3 -I "$T/bar_windows.py" Twin:2 Editor:1 &
# The height of the clicks, and where the app with two windows is.
for size in Compact:880:837 Normal:876:843 Large:872:849; do
    IFS=: read -r size y twin <<<"$size"
    echo "{\"appearance\": {\"bar_size\": \"$size\"}}" >"$XDG_CONFIG_HOME/ShellWiz/desktop.json"
    desktop
    app=$!
    "$XT" move 700 300 sleep .3; picture "$size-1"
    echo "$size work area: $(xprop -root _NET_WORKAREA | cut -d= -f2 | cut -d, -f1-4)"
    # The clock opens the calendar.
    "$XT" click 1360 $y sleep .8; picture "$size-2-panel"
    "$XT" key Escape sleep .5
    # The pointer over the app with two windows.
    "$XT" move $twin $y sleep 1.2 still shot "$T/bar_heights-$size-3-preview.png"
    kill $app; wait $app 2>/dev/null
done
grep -i panic "$T/shell.log"
