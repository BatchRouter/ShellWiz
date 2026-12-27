# A made-up computer with two snapshots. Nothing real is read, restored or restarted.
R=/tmp/restore-root
mkdir -p $R/usr/bin $R/etc/timeshift $R/dev/disk/by-uuid $R/dev/disk/by-label $R/bin
touch $R/disk
ln -s $R/disk $R/dev/disk/by-uuid/ab-1
ln -s $R/disk $R/dev/disk/by-label/Backups
cat > $R/etc/timeshift/timeshift.json <<'END'
{
  "backup_device_uuid" : "ab-1",
  "do_first_run" : "false",
  "schedule_monthly" : "false",
  "schedule_weekly" : "false",
  "schedule_daily" : "true",
  "schedule_hourly" : "false",
  "schedule_boot" : "false",
  "count_monthly" : "2",
  "count_weekly" : "3",
  "count_daily" : "5",
  "count_hourly" : "6",
  "count_boot" : "5"
}
END
cat > $R/usr/bin/timeshift <<'END'
#!/bin/sh
case $1 in
--help) echo "--scripted --yes --skip-grub"; exit ;;
esac
echo "snapshots $*" >> "$CALLS"
case $1 in
--list)
    echo 'Num     Name                 Tags  Description'
    echo '0    >  2026-11-02_09-15-00  O     Before the new driver'
    echo '1    >  2026-12-01_18-40-00  D' ;;
--create) sleep 1 ;;
--restore) echo "Backup Device: /dev/sdb1"; sleep 5; [ ! -e /tmp/restore-root/fail ] ;;
esac
END
cat > $R/bin/pkexec <<'END'
#!/bin/sh
# Runs against the made-up computer only.
echo pkexec >> "$CALLS"
[ ! -e /tmp/restore-root/refuse ] || exit 126
case "$*" in *restore-root/usr/bin/timeshift*) ;; *) exit 1 ;; esac
case $1 in /bin/sh | /tmp/restore-root/*) exec "$@" ;; esac
exit 1
END
chmod +x $R/usr/bin/timeshift $R/bin/pkexec
echo 12 > $R/battery
export SHELLWIZ_BACKUP_ROOT=$R PATH=$R/bin:$PATH
