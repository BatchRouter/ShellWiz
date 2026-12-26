# Saved passwords in a real keyring of the box: a wrong and the right password
# of the person, showing one, a key that is no text, search, removing one, and
# a keyring with a password of its own.
search passwords; sleep 1; shot 1-asks
at 700 200 .3; "$XT" type wrongguess1 key Return sleep 2; shot 2-wrong
at 700 200 .3; "$XT" type oldsecret1 key Return sleep 2.5; shot 3-list
at 882 440 1.5; shot 4-shown
at 882 340 1.5; shot 5-no-text
at 385 295 .3; "$XT" type "anna mail" sleep .5; shot 6-found
at 949 440 .6; shot 7-asks-to-remove
python3 -I "$T/fill_keyring.py" list | sort | sed 's/^/before the yes: /'
at 305 520 2; shot 8-removed
python3 -I "$T/fill_keyring.py" list | sort | sed 's/^/after the yes: /'
at 918 164 3; shot 9-unlock
