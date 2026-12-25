# Made-up counters of one wireless card, and a month of counted days. The real
# counters are not read.
export SHELLWIZ_HW_ROOT=$T/hw
put() { mkdir -p "$(dirname "$T/hw/$1")"; echo "$2" >"$T/hw/$1"; }
put proc/sys/kernel/random/boot_id box
put sys/class/net/wlan0/ifindex 3
put sys/class/net/wlan0/statistics/rx_bytes 1250000000
put sys/class/net/wlan0/statistics/tx_bytes 140000000
mkdir -p "$T/hw/sys/class/net/wlan0/device" "$T/hw/sys/class/net/wlan0/wireless" "$XDG_CONFIG_HOME/ShellWiz"
python3 -I - "$XDG_CONFIG_HOME/ShellWiz/data-used.json" <<'END'
import datetime, json, sys
today = datetime.date.today()
days = {}
for back in range(1, 30):
    day = str(today - datetime.timedelta(days=back))
    days[day] = {'Home': [(back * 37 % 11) * 90000000, (back * 7 % 5) * 9000000]}
    if back % 6 == 0:
        days[day]['Cafe'] = [back * 4000000, 1000000]
last = {'wlan0': {'index': 3, 'received': 1000000000, 'sent': 100000000, 'network': 'Home'}}
json.dump({'boot': 'box', 'last': last, 'days': days}, open(sys.argv[1], 'w'))
END
