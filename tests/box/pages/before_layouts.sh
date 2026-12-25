export GSETTINGS_BACKEND=keyfile
: > $T/refuse; : > $T/missing
[ -n "$MISSING" ] && echo org.cinnamon.desktop.input-sources > $T/missing
gsettings set org.cinnamon.desktop.input-sources sources "[('xkb', 'us'), ('xkb', 'se+nodeadkeys'), ('ibus', 'mozc-jp')]"
gsettings set org.cinnamon.desktop.input-sources xkb-options "['terminate:ctrl_alt_bksp']"
