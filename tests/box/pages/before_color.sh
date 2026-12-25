source "$T/before_hardware.sh"
# A good profile, a text file that only looks like one, and a made-up file picker.
python3 -I -c '
b=bytearray(256); b[0:4]=(256).to_bytes(4,"big"); b[12:16]=b"mntr"; b[16:20]=b"RGB "; b[36:40]=b"acsp"
open("'"$T"'/Studio.icc","wb").write(b)'
echo 'not a profile' >"$T/Broken.icc"
printf '#!/bin/sh\ncat "$T/picked"\n' >"$T/bin-hardware/zenity"
chmod +x "$T/bin-hardware/zenity"
