# Made-up apps in boxes and a made-up sound server. The real tools are hidden.
mkdir -p "$T/bin-permissions" "$T/flatpak" "$XDG_DATA_HOME/applications"
for app in Chat Maps Stubborn; do
    printf '[Desktop Entry]\nType=Application\nName=Example %s\nExec=true\n' $app \
        >"$XDG_DATA_HOME/applications/org.example.$app.desktop"
done
cat >"$T/bin-permissions/flatpak" <<'END'
#!/usr/bin/python3 -I
import os, sys
box = os.environ['T'] + '/flatpak/'
words = sys.argv[1:]
apps = {
    'org.example.Chat': '[Context]\nsockets=x11;pulseaudio;\ndevices=all;\nfilesystems=xdg-download;xdg-pictures:ro;\n',
    'org.example.Stubborn': '[Context]\nfilesystems=host;\n[Session Bus Policy]\norg.freedesktop.Flatpak=talk\n',
}
def saved(app):
    try: return open(box + app).read()
    except OSError: return ''
if words[0] == 'list':
    print('\n'.join(apps))
elif words[0] == 'info':
    print(apps.get(words[-1], ''))
elif '--show' in words:
    if '--user' in words and words[-1] in apps: print(saved(words[-1]))
else:
    with open(os.environ['CALLS'], 'a') as calls: print('flatpak', *words, file=calls)
    app = words[-1]
    if app == 'org.example.Stubborn': sys.exit('error: not allowed')
    context = {}
    for line in saved(app).splitlines()[1:]:
        key, value = line.split('=', 1)
        context[key] = [item for item in value.split(';') if item]
    for word in words[2:-1]:
        option, value = word.split('=', 1)
        off = option.startswith('--no')
        key = {'device': 'devices', 'socket': 'sockets', 'filesystem': 'filesystems'}[option[4 if off else 2:]]
        name = value.split(':')[0]
        kept = [item for item in context.get(key, []) if item.lstrip('!').split(':')[0] != name]
        context[key] = kept + [('!' + name) if off else value]
    with open(box + app, 'w') as out:
        out.write('[Context]\n' + ''.join('%s=%s;\n' % (k, ';'.join(v)) for k, v in context.items()))
END
cat >"$T/bin-permissions/pw-dump" <<'END'
#!/bin/sh
echo '[{"id":1,"type":"PipeWire:Interface:Client","info":{"props":{"application.name":"Chat","pipewire.access.portal.app_id":"org.example.Chat"}}},
{"id":10,"type":"PipeWire:Interface:Node","info":{"state":"running","props":{"media.class":"Audio/Source"}}},
{"id":20,"type":"PipeWire:Interface:Node","info":{"state":"running","props":{"media.class":"Stream/Input/Audio","client.id":1}}},
{"id":30,"type":"PipeWire:Interface:Link","info":{"output-node-id":10,"input-node-id":20}}]'
END
chmod +x "$T"/bin-permissions/*
export PATH=$T/bin-permissions:$PATH
