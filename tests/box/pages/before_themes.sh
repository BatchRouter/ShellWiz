# A desktop picture with a clear color.
mkdir -p "$HOME/Pictures"
python3 -I -c 'import sys; from PIL import Image
Image.effect_noise((1440, 900), 60).convert("L").point(lambda v: v // 2 + 60).save(sys.argv[1] + ".gray.png")
gray = Image.open(sys.argv[1] + ".gray.png")
Image.merge("RGB", (gray.point(lambda v: v // 3), gray, gray.point(lambda v: v // 2))).save(sys.argv[1])
' "$HOME/Pictures/forest.png"
gsettings set org.cinnamon.desktop.background picture-uri "file://$HOME/Pictures/forest.png"
