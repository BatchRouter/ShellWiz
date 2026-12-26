# The emoji panel with animations off and without a color emoji font.
window_manager
mkdir -p "$XDG_CONFIG_HOME/ShellWiz"
picture() { "$XT" still 3 shot "$T/emoji_looks-$1.png"; }
desktop
"$BIN" --do emoji; sleep 2; picture 1-color
"$XT" key Escape sleep .5
gsettings set org.cinnamon.desktop.interface enable-animations false
sleep 1
"$BIN" --do emoji; sleep .3; "$XT" shot "$T/emoji_looks-2-no-animations.png"
"$XT" key Escape sleep .5
kill %% 2>/dev/null
# Fontconfig with one plain folder of fonts, so there is no color font.
cat >"$T/fonts.conf" <<F
<fontconfig><dir>/usr/share/fonts/truetype/dejavu</dir><cachedir>$T/home/.cache/fc</cachedir></fontconfig>
F
export FONTCONFIG_FILE=$T/fonts.conf
desktop
"$BIN" --do emoji; sleep 2.5; picture 3-no-color-font
"$XT" type "arrow" sleep .8; picture 4-arrows
grep -i -E "panic|emoji" "$T/shell.log" | head
