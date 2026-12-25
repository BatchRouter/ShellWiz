# The launcher on a small screen, and how it opens.
window_manager
gsettings set org.cinnamon.desktop.interface enable-animations true
mkdir -p "$XDG_CONFIG_HOME/ShellWiz"
desktop
"$BIN" --settings taskbar; "$XT" sleep 1.5 still
"$XT" click ${PICK:-480 210} sleep .6 still shot "$T/small-1-chosen.png" key Alt_L+F4 sleep .6
"$XT" key Super_L sleep .03 shot "$T/small-2-opening.png" still shot "$T/small-3-open.png"
"$XT" type not sleep .8 still shot "$T/small-4-results.png" key Escape sleep .4 key Escape sleep .03 shot "$T/small-5-closing.png" still shot "$T/small-6-closed.png"
grep -i panic "$T/shell.log"
