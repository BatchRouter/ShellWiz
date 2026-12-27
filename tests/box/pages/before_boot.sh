# A made-up computer with two systems. Nothing real is read or written.
R=/tmp/boot-root
mkdir -p $R/etc/default/grub.d $R/boot/grub $R/usr/sbin
printf '%s\n' '# If you change this file, run update-grub.' GRUB_DEFAULT=0 GRUB_TIMEOUT_STYLE=hidden GRUB_TIMEOUT=0 > $R/etc/default/grub
cp "$T/bin-boot/grub.cfg" $R/boot/grub/grub.cfg
cp "$T/bin-boot/grub.cfg" $R/made
echo kernel > $R/boot/vmlinuz-6.8.0-50-generic
: > $R/boot/grub/grubenv
touch $R/usr/sbin/grub-mkconfig
export SHELLWIZ_BOOT_ROOT=$R PATH=$T/bin-boot:$PATH
: > "$T/refuse"
