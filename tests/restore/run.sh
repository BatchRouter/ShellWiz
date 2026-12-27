#!/bin/bash
# Goes back to a snapshot on a small virtual computer with a whole Ubuntu:
#     tests/restore/run.sh [uuid|label]
# It says how the list of drives names them. Timeshift cannot start with labels,
# and then nothing may change. Needs KVM, qemu-utils and cloud-image-utils, and
# fetches about 600 MB.
set -eu
drives=${1:-uuid}
here=$(dirname "$(readlink -f "$0")")
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
cd "$work"
curl -fsSLo base.img https://cloud-images.ubuntu.com/noble/current/noble-server-cloudimg-amd64.img
qemu-img create -q -f qcow2 -b base.img -F qcow2 system.qcow2 12G
truncate -s 14G backups.img
mkfs.ext4 -q -L Backups backups.img
python3 - "$here" "$drives" >user-data <<'P'
import base64, re, sys
here, drives = sys.argv[1:]
source = open(f"{here}/../../src/linux/pages/backup.rs").read()
source = source[:source.index("#[cfg(test)]")]
# The scripts as the page starts them.
scripts = re.findall(r'r#"(.*?)"#', source, re.S)
script = lambda part: next(text for text in scripts if part in text)
unit = """[Unit]
After=multi-user.target
[Service]
Type=oneshot
TimeoutStartSec=infinity
ExecStart=/usr/local/bin/step.sh
[Install]
WantedBy=multi-user.target
"""
files = [
    ("/usr/local/bin/step.sh", open(f"{here}/step.sh").read(), "0755"),
    ("/usr/local/share/restore.sh", script("--restore"), "0644"),
    ("/usr/local/share/schedule.sh", script("list()") + script("schedule_$level"), "0644"),
    ("/usr/local/share/drives", drives, "0644"),
    ("/etc/systemd/system/wiz-step.service", unit, "0644"),
]
print("#cloud-config\nwrite_files:")
for path, text, mode in files:
    print(f"- path: {path}\n  permissions: '{mode}'\n  encoding: b64")
    print(f"  content: {base64.b64encode(text.encode()).decode()}")
print("runcmd:\n- [systemctl, daemon-reload]\n- [/usr/local/bin/step.sh]")
P
cloud-localds seed.img user-data
timeout 900 qemu-system-x86_64 -accel kvm -cpu host -m 4000 -smp 4 -display none \
    -drive file=system.qcow2,if=virtio -drive file=backups.img,if=virtio,format=raw \
    -drive file=seed.img,if=virtio,format=raw -nic user,model=virtio \
    -serial file:serial.txt -monitor none || echo "The small computer ended with $?"
tr -d '\r' <serial.txt | grep -ao "WIZ .*" | sed 's/^WIZ //' | tee said.txt

often="timers: 0
saving how often: 0
timers: 2
saving how often: 0
timers: 0"
later="mark: after
file from later: there
app from later: there
personal file: kept"
if [ "$drives" = uuid ]; then
    came="restarted by itself: yes
mark: before
file from later: gone
app from later: gone
personal file: kept"
else
    came="SAY:Going back could not start, so nothing was changed. Try it in Timeshift.
ended without a restart
== after the restart
restarted by itself: no
$later"
fi
for part in "$often" "$later" "$came"; do
    [[ $(<said.txt) == *"$part"* ]] || { echo "Expected:"; echo "$part"; tail -40 serial.txt; exit 1; }
done
echo "As expected."
