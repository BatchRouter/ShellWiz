# Every settings page once.
for id in home network bluetooth vpn firewall display sound mouse gestures \
    keyboard printers themes fonts desktop taskbar icons apps notifications \
    multitasking shortcuts accounts lock greeter privacy language clock access \
    power updates storage backup shell windows about; do
    search "$id"
    shot "$id"
done
