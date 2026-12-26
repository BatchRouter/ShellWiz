# Fingerprints, with a made-up reader: the password, adding, testing, removing
# and leaving the page in the middle.
"$XT" click $((WX + 933)) $((WY + 26)) sleep 1
search accounts; sleep 2
press() { "$XT" click "$1" "$2" sleep "${3:-.6}"; }
see() { "$XT" move 1900 1200 still 2 shot "$T/$PAGE-$1.png"; }
password() { "$XT" type "$1" key Return sleep 2; }
says() { printf '%s\n' "$@" > "$T/finger"; sleep 2; }
see 1-card
press 371 627; see 2-chosen
press 330 748; see 3-password
press 1740 810 .3; password wrongguess1; see 4-wrong
press 1740 830 .3; password oldsecret1; see 5-touch
says enroll-stage-passed enroll-stage-passed enroll-finger-not-centered; sleep 1; see 6-move
says enroll-stage-passed enroll-remove-and-retry; see 7-lift
says enroll-stage-passed enroll-stage-passed enroll-completed; sleep 2; see 8-added
press 320 786 1.5; see 9-test
says verify-match; see 10-known
press 320 786 1.5; says verify-no-match; see 11-unknown
press 1832 564; see 12-asks
press 1740 826 .3; password oldsecret1; sleep 1; see 13-removed
# Leaving the page in the middle gives the reader back.
press 547 627; press 330 748; press 1740 810 .3; password oldsecret1
echo "leaving the page" >> "$CALLS"
search sound; sleep 5; see 14-left
echo "five seconds later" >> "$CALLS"
