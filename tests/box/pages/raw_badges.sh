# Counts, progress and the attention look on app icons, and buttons of a music
# player under its preview.
window_manager
mkdir -p "$XDG_DATA_HOME/applications"
for app in mail tune; do
    printf '[Desktop Entry]\nType=Application\nName=%s\nExec=true\nStartupWMClass=%s\nIcon=%s\n' \
        "${app^}" "${app^}" "$([ $app = mail ] && echo internet-mail || echo multimedia-player)" \
        >"$XDG_DATA_HOME/applications/$app.desktop"
done
desktop
python3 -I "$T/app_made_up.py" mail 2 &
# Another sender reports for it, so that the button stays when that one leaves.
python3 -I "$T/app_made_up.py" mail 0 report & mail=$!
python3 -I "$T/app_made_up.py" tune 1 player >"$T/tune.log" & tune=$!
"$XT" sleep 2.5 move 700 300 still
picture() { "$XT" move 700 300 sleep "${2:-1}" still shot "$T/badges-$1.png"; }
say() { echo "$*" >"$T/mail.report"; }
picture 1-none
say count=3 count-visible=1; picture 2-count
say count=1234 count-visible=1 progress=0.6 progress-visible=1; picture 3-much
say count=3 progress=2.5 urgent=1; picture 4-urgent
kill $mail; picture 5-gone 1.5
grep -i panic "$T/shell.log"
cat "$T/tune.log"
