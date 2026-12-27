# A made-up system, so no real account is shown and nothing real is written.
R=/tmp/greeter-root
mkdir -p $R/usr/{sbin,bin,share,local/share} $R/etc/{lightdm,X11} "$HOME/Pictures"
touch $R/usr/sbin/{lightdm,slick-greeter,guest-account}
[ -n "$MISSING" ] && echo /usr/sbin/gdm3 > $R/etc/X11/default-display-manager || echo /usr/sbin/lightdm > $R/etc/X11/default-display-manager
for d in themes icons onboard; do ln -s /usr/share/$d $R/usr/share/$d; done
printf 'alex:x:1000:1000:Alex Example:/home/alex:/bin/bash\nsam:x:1001:1001::/home/sam:/bin/bash\n' > $R/etc/passwd
cp /usr/share/backgrounds/linuxmint/default_background.jpg "$HOME/Pictures/our summer.jpg"
export SHELLWIZ_GREETER_ROOT=$R PATH=$T/bin-greeter:$PATH
: > $T/refuse
