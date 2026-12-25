# What the made-up computer has written down.
files() { { echo "== settings"; grep -v '^#' /tmp/boot-root/etc/default/grub; echo "== list"; head -1 /tmp/boot-root/boot/grub/grub.cfg; echo "== notes"; cat /tmp/boot-root/boot/grub/grubenv; ls -A /tmp/boot-root/etc/default /tmp/boot-root/boot/grub | tr '\n' ' '; echo; } >> "$CALLS"; }
search boot; sleep 2; shot 1-page
at 944 214 .8                    # show the list
at 835 164 .8; shot 2-choices
at 804 269 2                     # read the systems
at 835 164 .8; shot 3-systems
at 746 302 .8                    # Windows
at 285 299 .5; shot 4-saving
sleep 2.5; shot 5-saved; files
at 928 392 1.5; shot 6-once; files
# The drive with the other system is gone.
sed -i s/osprober-efi-6A3F/osprober-efi-0000/ /tmp/boot-root/made
at 835 164 .8; at 746 205 .8     # the first in the list
at 285 299 2.5; shot 7-lost; files
at 482 340 2.5; shot 8-without; files
at 920 392 1.5; files            # forget the next start
echo pkexec > "$T/refuse"
at 944 214 .8; at 285 249 1.5; shot 9-refused; files
