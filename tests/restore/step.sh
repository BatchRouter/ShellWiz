#!/bin/bash
# Runs in the small computer: once to save, change and go back, and once more
# after the restart to look what came of it. What it says goes to the console at
# the end: the login prompt cuts off who writes there from the start.
exec >>/home/ubuntu/said 2>&1 </dev/null
state=/home/ubuntu/state
say() { echo "WIZ $*"; }
look() {
    say "mark: $(cat /etc/wiz-mark)"
    say "file from later: $([ -e /etc/later ] && echo there || echo gone)"
    say "app from later: $(command -v hello >/dev/null && echo there || echo gone)"
    say "personal file: $(cat /home/ubuntu/personal)"
}
# As pkexec starts it: without a terminal and with few variables.
admin() {
    script=$(cat "/usr/local/share/$1.sh"); shift
    env -i PATH=/usr/sbin:/usr/bin:/sbin:/bin /bin/sh -c "$script" backup /usr/bin/timeshift "$@"
}
timers() { say "timers: $(grep -h "^[^#].*timeshift" /etc/cron.d/* 2>/dev/null | wc -l)"; }
often() {
    admin schedule /etc/timeshift/timeshift.json "$@" >/dev/null
    say "saving how often: $?"
    timers
}
if [ -e "$state" ]; then
    say "== after the restart"
    say "restarted by itself: $(cat "$state")"
    look
    cat /home/ubuntu/said >/dev/ttyS0
    sleep 3
    systemctl poweroff
    exit
fi
export DEBIAN_FRONTEND=noninteractive
apt-get update -q >/dev/null && apt-get install -y -q timeshift >/dev/null
say "$(timeshift --version | tail -1)"
uuid=$(blkid -s UUID -o value /dev/disk/by-label/Backups)
sed -e "s/\"backup_device_uuid\" : \"\"/\"backup_device_uuid\" : \"$uuid\"/" \
    -e 's/"do_first_run" : "true"/"do_first_run" : "false"/' \
    /etc/timeshift/default.json >/etc/timeshift/timeshift.json

say "== how often"
timers
often monthly:false:2 weekly:true:4 daily:false:5 hourly:false:6 boot:true:3
often monthly:false:2 weekly:false:4 daily:false:5 hourly:false:6 boot:false:3

# A usual installation names its drives by their number, a cloud image by label.
if [ "$(cat /usr/local/share/drives)" = uuid ]; then
    for at in / /boot /boot/efi; do
        label=$(findmnt -no LABEL $at) id=$(findmnt -no UUID $at)
        sed -i "s|^LABEL=$label\b|UUID=$id|" /etc/fstab
    done
fi
echo before >/etc/wiz-mark
systemctl enable wiz-step
timeshift --create --scripted --comments first >/dev/null
echo after >/etc/wiz-mark
touch /etc/later
apt-get install -y -q hello >/dev/null
echo kept >/home/ubuntu/personal
name=$(timeshift --list --scripted | grep -oE '[0-9]{4}-[0-9-]+_[0-9-]+' | head -1)
say "== before going back to $name"
look
echo yes >"$state"
sync
admin restore "$name" yes 2>&1 | grep --line-buffered "SAY:" | sed -u 's/^/WIZ /'
say "ended without a restart"
echo no >"$state"
sync
systemctl reboot
