# The card for short codes on the Shortcuts page. Run with SIZE=1920x1440, and
# once more with LOOK=light.
listeners() { cat /proc/[0-9]*/task/*/comm 2>/dev/null | grep -c '^shellwiz-codes'; }
search shortcuts
"$XT" move $((WX + 600)) $((WY + 400)) wheel 40 sleep 1
shot 1-card
