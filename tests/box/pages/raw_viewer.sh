# The viewer from the desktop's own program: a name that is no text, the next
# picture, and started without a file.
mkdir -p "$HOME/Pictures/Trip"
python3 -I - "$HOME/Pictures/Trip" <<'PY'
import os, sys
from PIL import Image, ImageDraw
for name, color in ((b'a-lake.png', '#2a6f9e'), (b'b-\xff-forest.png', '#2f7d4f')):
    image = Image.new('RGB', (900, 600), color)
    ImageDraw.Draw(image).ellipse((300, 150, 600, 450), fill='white')
    with open(os.path.join(os.fsencode(sys.argv[1]), name), 'wb') as file:
        image.save(file, 'PNG')
PY
window_manager
desktop
picture() { "$XT" still shot "$T/viewer-$1.png"; }
"$BIN" --view "$HOME/Pictures/Trip/"b-* & "$XT" sleep 4
picture 1-odd-name
"$XT" key Left sleep 1.5; picture 2-other
"$XT" key Escape sleep 1
wait $! && echo "OK closed with Escape"
"$BIN" --view & "$XT" sleep 4
picture 3-without-a-file
kill $!
"$BIN" --view "$HOME/not there.png" & "$XT" sleep 3
picture 4-missing
kill $!
