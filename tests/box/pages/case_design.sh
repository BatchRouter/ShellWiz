# The pictures of docs/design.md: a page, and a question inside a page. Run it
# again with LOOK=light for the other half of the first one.
search notifications; at 936 159 .5; shot page
[ -n "$LOOK" ] && return
search passwords; sleep 1; at 700 200 .3; "$XT" type oldsecret1 key Return sleep 2.5
at 385 295 .3; "$XT" type "anna mail" sleep .5; at 949 340 .8; shot question
