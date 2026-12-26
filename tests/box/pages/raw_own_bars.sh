# Apps with a title bar of their own: the card on the page Themes with a real
# Firefox and made-up settings of Chrome and an editor. LIMIT=170.
fox=$HOME/.mozilla/firefox/abc.default-release
chrome=$XDG_CONFIG_HOME/google-chrome
mkdir -p "$fox" "$chrome/Default" "$chrome/Profile 1" "$XDG_CONFIG_HOME/Code/User"
cat >"$fox/prefs.js" <<'END'
// Made up
user_pref("browser.aboutwelcome.enabled", false);
user_pref("browser.shell.checkDefaultBrowser", false);
user_pref("datareporting.policy.dataSubmissionEnabled", false);
user_pref("browser.startup.page", 0);
END
echo '{"browser":{"window_placement":{"bottom":900}},"profile":{"name":"Anna"}}' >"$chrome/Default/Preferences"
echo '{"browser":{"custom_chrome_frame":true},"profile":{"name":"Work"}}' >"$chrome/Profile 1/Preferences"
printf '{\n    // Mine\n    "editor.fontSize": 15,\n}\n' >"$XDG_CONFIG_HOME/Code/User/settings.json"
window_manager
desktop
picture() { "$XT" still shot "$T/own_bars-$1.png"; }
browse() {
    firefox --no-remote --profile "$fox" about:logo >>"$T/firefox.log" 2>&1 &
    browser=$!
    "$XT" sleep "${1:-12}" move 720 860
}
leave() {
    "$XT" key Control_L+q sleep 3
    kill $browser 2>/dev/null; wait $browser 2>/dev/null
}
said() {
    echo "$1: $(grep -h inTitlebar "$fox/prefs.js") $(grep -oh '"custom_chrome_frame":[a-z]*' "$chrome"/*/Preferences | tr '\n' ' ')$(grep -h titleBar "$XDG_CONFIG_HOME/Code/User/settings.json")"
}
card() {
    "$BIN" --settings themes
    "$XT" sleep 2.5 move 900 500 wheel 40 sleep 1 still
}
if command -v firefox >/dev/null; then browse 14; picture 1-own-bar; fi
card; picture 2-close-first
if command -v firefox >/dev/null; then "$XT" click 200 32 sleep .5; leave; "$XT" sleep 3; fi
said before
choose() { "$XT" click 1130 "$1" sleep .6 key "$2" sleep .3; [ "$1" = 356 ] && picture "3-list-$2"; "$XT" key Return sleep 1.5 still; }
card
for row in 356 402 443; do choose $row s; done
picture 4-chosen
said same
if command -v firefox >/dev/null; then browse 8; picture 5-same-bar; leave; fi
card
choose 356 i; said 'Firefox its own'
if command -v firefox >/dev/null; then browse 8; picture 6-own-bar; leave; fi
card
for row in 356 402 443; do choose $row t; done
said 'left to the apps'
picture 7-left
