# How often snapshots are saved, on the made-up computer of `restore`.
search backup; sleep 1.5; shot 1
at 944 366 1; shot 2-changed
at 285 547 2.5; shot 3-saved
grep '"\(schedule\|count\)_\(week\|dai\)ly' /tmp/restore-root/etc/timeshift/timeshift.json
