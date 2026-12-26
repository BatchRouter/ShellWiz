# Saved passwords: a wrong and the right password of the person, search, showing
# one, removing one, and a keyring that is locked.
search passwords; sleep 1; shot 1-asks
at 700 200 .3; "$XT" type wrongguess1 key Return sleep 2; shot 2-wrong
at 700 200 .3; "$XT" type oldsecret1 key Return sleep 2.5; shot 3-list
