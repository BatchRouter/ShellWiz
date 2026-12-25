# No store, no apps in boxes and no sound server.
mkdir -p "$T/bin-none"
printf '#!/bin/sh\nexit 1\n' >"$T/bin-none/flatpak"
cp "$T/bin-none/flatpak" "$T/bin-none/pw-dump"
chmod +x "$T"/bin-none/*
export PATH=$T/bin-none:$PATH
