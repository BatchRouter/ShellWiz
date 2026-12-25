# The meters on the taskbar, and the settings that turn them on.
window_manager
mkdir -p "$XDG_CONFIG_HOME/ShellWiz"
on() {
    printf '{"appearance":{"meter_processor":%s,"meter_memory":%s,"meter_graphics":%s,"meter_network":%s}}' \
        $1 $1 $1 $1 >"$XDG_CONFIG_HOME/ShellWiz/desktop.json"
}
on true
desktop
"$XT" move 700 300 sleep 8 still shot "$T/meters-1-on.png"
"$XT" move ${METER:-1093} 875 sleep 3 shot "$T/meters-2-tooltip.png"
"$BIN" --settings taskbar
"$XT" sleep 4 move 720 450 wheel 12 sleep 2 still shot "$T/meters-3-settings.png"
"$XT" wheel 6 sleep 1 still shot "$T/meters-4-settings.png"
grep -i panic "$T/shell.log"
