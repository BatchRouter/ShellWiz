# The emoji panel as it opens, without and with animations off. Run also with
# LOOK=light, and with LOOK=plain for a system without a color emoji font.
window_manager
picture() { "$XT" still 3 shot "$T/emoji_looks-$1.png"; }
if [[ $LOOK == *plain* ]]; then
    # Fontconfig with one plain folder of fonts, so there is no color font.
    cat >"$T/fonts.conf" <<F
<fontconfig><dir>/usr/share/fonts/truetype/dejavu</dir><cachedir>$T/home/.cache/fc</cachedir></fontconfig>
F
    export FONTCONFIG_FILE=$T/fonts.conf
fi
desktop
"$BIN" --do emoji; sleep 2.5; picture 1-opened
"$XT" type "arrow" sleep .8; picture 2-arrows
"$XT" key Escape key Escape sleep .8
gsettings set org.cinnamon.desktop.interface enable-animations false
sleep 1
"$BIN" --do emoji; sleep .3; "$XT" shot "$T/emoji_looks-3-no-animations.png"
grep -i -E "panic|emoji" "$T/shell.log" | head
