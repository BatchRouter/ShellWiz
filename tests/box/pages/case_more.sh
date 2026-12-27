# Films: More options opens and closes, and what is below moves along.
search sound; "$XT" sleep 1.5 still; shot 1
film() { "$(dirname "$XT")/film.py" "$T/more-$1.png" 1.2 $((WX + 230)) $((WY + 60)) 740 600 & sleep .3; }
film open; at 300 274 1.2; shot 2
film close; at 300 274 1.2; shot 3
