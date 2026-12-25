search bluetooth; sleep 2.5; shot 1
at 311 425 3.5; shot 2
at 927 521 2; shot 3
at 280 226 3; shot 4
at 927 520 2; shot 5
at 291 226 2; shot 6
at 872 317 2; shot 7
at 927 545 9; shot 8                        # keyboard code typed
control(){ dbus-send --bus="$DBUS_SYSTEM_BUS_ADDRESS" --dest=org.bluez --type=method_call --print-reply /org/bluez org.mock.Control.$1 >/dev/null; sleep 3.5; }
control Block; shot 9
control Vanish; shot 10
