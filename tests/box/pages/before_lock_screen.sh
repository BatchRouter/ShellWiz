export GSETTINGS_BACKEND=keyfile
: > $T/refuse; : > $T/missing
[ -n "$MISSING" ] && echo org.cinnamon.desktop.screensaver > $T/missing
gsettings set org.cinnamon.desktop.screensaver default-message "it's \"mine\""
echo ready >> $CALLS
