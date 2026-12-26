# Two desktop pictures, and a file window that answers with the path in
# $T/answer, or saves there.
source "$T/before_themes.sh"
python3 -I -c 'import sys; from PIL import Image
Image.linear_gradient("L").resize((1600, 1000)).save(sys.argv[1] + ".gray.png")
gray = Image.open(sys.argv[1] + ".gray.png")
Image.merge("RGB", (gray, gray.point(lambda v: v // 2 + 40), gray.point(lambda v: 120 - v // 3))).save(sys.argv[1])
' "$HOME/Pictures/sunset.png"
rm -f "$HOME"/Pictures/*.gray.png
printf '#!/bin/sh\necho "zenity $*" >>"$CALLS"\ncat "%s/answer"\n' "$T" >"$T/bin/zenity"
chmod +x "$T/bin/zenity"
