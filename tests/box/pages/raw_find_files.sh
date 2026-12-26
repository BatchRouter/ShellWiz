# Search for files with the real srw: without an index there is the row that
# offers one, nothing is listed before it is clicked, and afterwards the names
# come from the index. Needs srw on the PATH.
command -v srw >/dev/null || echo "WRONG srw is not installed"
window_manager
picture() { "$XT" move 1100 200 still shot "$T/find_files-$1.png"; }
# No index of this computer may be seen.
mkdir -p "$T/bin-find"; printf '#!/bin/sh\nexit 1\n' >"$T/bin-find/plocate"
chmod +x "$T/bin-find/plocate"; export PATH=$T/bin-find:$PATH
mkdir -p "$HOME/Documents/Plans" "$HOME/Downloads"
touch "$HOME/Documents/quarterly budget.txt" "$HOME/Documents/Plans/budget 2027.ods" "$HOME/Downloads/budget-draft.pdf"
desktop
"$XT" click 514 875 sleep .5 type budget sleep 1.5; picture offer
echo "before the click: $(srw --json status)"
"$XT" click ${OFFER:-514 400} sleep 1.5; picture made
echo "after the click: $(srw --json status)"
"$XT" key BackSpace sleep 1.2; picture found
"$XT" key Escape sleep .3 key Escape sleep .5
grep -i panic "$T/shell.log"
