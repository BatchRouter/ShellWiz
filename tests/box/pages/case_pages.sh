# Every settings page once, the first half. `pages_more` has the others.
for id in home network bluetooth vpn firewall display sound mouse gestures \
    keyboard printers themes fonts desktop taskbar icons apps notifications \
    multitasking; do
    search "$id"
    shot "$id"
done
