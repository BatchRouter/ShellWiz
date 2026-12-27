# What the cases of the new widgets share: a layout, pictures, a player and a
# program that answers like the weather service.

# layout SIZE kind:x:y ...: only these widgets, at these places.
layout() {
    python3 -I - "$XDG_CONFIG_HOME/ShellWiz/widgets.json" "$HOME/pictures" "$@" <<'PY'
import json, sys
path, folder, size, *wanted = sys.argv[1:]
entries = [{"kind": kind, "on": False, "switch": True, "size": "medium"}
           for kind in ("clock", "storage", "load")]
for word in wanted:
    kind, x, y = word.split(":")
    entries.append({"kind": kind, "on": True, "size": size,
                    "place": {"right": False, "bottom": False, "x": float(x), "y": float(y)}})
json.dump({"displays": {"XWAYLAND0": entries}, "photos": {"folder": folder, "turn": "day"}},
          open(path, "w"))
PY
}
made_up_pictures() {
    python3 -I - "$1" <<'PY'
import sys
from PIL import Image, ImageDraw
colors = [(200, 90, 60), (40, 120, 90), (60, 80, 170), (180, 150, 40), (120, 60, 140),
          (40, 140, 170), (150, 70, 70)]
for number, color in enumerate(colors):
    picture = Image.new("RGB", (2400, 1600), color)
    draw = ImageDraw.Draw(picture)
    draw.ellipse((700, 300, 1700, 1300), fill=(240, 235, 220))
    for bar in range(number + 1):
        draw.rectangle((900 + bar * 90, 650, 950 + bar * 90, 950), fill=color)
    picture.save(f"{sys.argv[1]}/{number + 1}.jpg")
PY
}
# A player with a title, an artist and a cover. It says what was pressed.
made_up_player() {
    python3 -I -c 'import sys; from PIL import Image, ImageDraw
p = Image.new("RGB", (400, 400), (90, 40, 120)); d = ImageDraw.Draw(p)
d.ellipse((80, 80, 320, 320), fill=(240, 180, 90)); p.save(sys.argv[1])' "$T/cover.png"
    cat >"$T/player.py" <<'PY'
import dbus, dbus.service, os
from dbus.mainloop.glib import DBusGMainLoop
from gi.repository import GLib
DBusGMainLoop(set_as_default=True)
bus = dbus.SessionBus()
IF = 'org.mpris.MediaPlayer2.Player'
class Player(dbus.service.Object):
    playing = True
    def values(self, interface):
        if interface != IF:
            return {'Identity': 'Tune', 'DesktopEntry': 'tune'}
        data = {'xesam:title': 'A made-up song with a rather long name', 'xesam:artist': dbus.Array(['Nobody'], signature='s'),
                'mpris:artUrl': 'file://' + os.environ['T'] + '/cover.png'}
        return {'PlaybackStatus': 'Playing' if self.playing else 'Paused', 'CanGoNext': True,
                'CanGoPrevious': True, 'CanPlay': True, 'CanPause': True,
                'Metadata': dbus.Dictionary(data, signature='sv')}
    @dbus.service.method('org.freedesktop.DBus.Properties', 'ss', 'v')
    def Get(self, interface, key): return self.values(interface)[key]
    @dbus.service.method('org.freedesktop.DBus.Properties', 's', 'a{sv}')
    def GetAll(self, interface): return self.values(interface)
    @dbus.service.signal('org.freedesktop.DBus.Properties', 'sa{sv}as')
    def PropertiesChanged(self, interface, changed, gone): pass
    @dbus.service.method(IF)
    def PlayPause(self):
        self.playing = not self.playing
        print('player: PlayPause', flush=True)
        self.PropertiesChanged(IF, {'PlaybackStatus': self.values(IF)['PlaybackStatus']}, [])
    @dbus.service.method(IF)
    def Next(self): print('player: Next', flush=True)
    @dbus.service.method(IF)
    def Previous(self): print('player: Previous', flush=True)
name = dbus.service.BusName('org.mpris.MediaPlayer2.tune', bus)
Player(bus, '/org/mpris/MediaPlayer2')
GLib.timeout_add_seconds(150, exit)
GLib.MainLoop().run()
PY
    python3 -I "$T/player.py" >>"$T/player.log" 2>&1 &
    player=$!
    sleep .5
}
# Stands in for the system's `curl`: it writes down what it was asked and
# answers with a made-up forecast, or fails while $T/no-network is there.
made_up_weather() {
    cat >"$T/bin-weather/curl" <<'END'
#!/bin/bash
printf 'curl' >>"$CALLS"; printf ' [%s]' "$@" >>"$CALLS"; echo >>"$CALLS"
[ -e "$T/no-network" ] && exit 6
exec python3 -I - <<'PY'
import json, time, sys
start = int(time.time()) // 3600 * 3600
words = ['clearsky_day', 'fair_day', 'partlycloudy_day', 'cloudy', 'lightrain',
         'heavyrainandthunder', 'snow', 'fog', 'clearsky_night', 'sleet']
series = []
for hour in range(120):
    at = time.strftime('%Y-%m-%dT%H:00:00Z', time.gmtime(start + hour * 3600))
    word = words[hour % len(words)] if hour < 20 else words[(hour // 24) * 3 % len(words)]
    series.append({'time': at, 'data': {'instant': {'details': {'air_temperature': -3 + hour % 9}},
                                        'next_1_hours': {'summary': {'symbol_code': word}}}})
later = time.strftime('%a, %d %b %Y %H:%M:%S GMT', time.gmtime(time.time() + 1800))
sys.stdout.write('HTTP/2 200 \r\nexpires: ' + later + '\r\nlast-modified: ' + later + '\r\n\r\n')
json.dump({'properties': {'timeseries': series}}, sys.stdout)
PY
END
    chmod +x "$T/bin-weather/curl"
}
