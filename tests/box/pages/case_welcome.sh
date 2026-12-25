# The five steps of the guide with a choice on the way, Back, Done, and Skip
# after opening it again from About.
where() {
    eval "$(xwininfo -name Settings 2>/dev/null |
        awk '/Absolute upper-left X/{print "WX="$NF} /Absolute upper-left Y/{print "WY="$NF}')"
}
next() { at 358 140 1; }
saved() { grep -oE '"(bar_size|left)": *[^,]*' "$XDG_CONFIG_HOME/ShellWiz/desktop.json" | tr '\n' ' '; echo; }
shot step1
next; shot step2
at 650 256 1.5; shot step2-large
echo "saved at once: $(saved)"
next; shot step3
next; sleep 1; shot step4
at 944 628 2; shot step4-pinned
next; sleep 1; shot step5
at 278 140 1; shot back
next; next; sleep 1; shot closed
"$BIN" --settings about; sleep 1.5; where; shot about
at 300 116 1.5; shot again
next; at 450 140 1.5; shot skipped
[ -e "$XDG_CONFIG_HOME/ShellWiz/welcomed" ] && echo "the first start is marked"
