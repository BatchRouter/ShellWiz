#!/usr/bin/python3 -I
"""Pretend CUPS tools, one script under each tool's name. Printers are made up."""
import json, os, sys
calls = os.environ['CALLS']; tool = os.path.basename(sys.argv[0]); args = sys.argv[1:]
folder = os.path.dirname(calls); path = os.path.join(folder, 'print.json')
if os.path.exists(path):
    state = json.load(open(path))
else:
    state = {'default': 'Office_Laser', 'jobs': ['Office_Laser-12'],
             'printers': {'Office_Laser': ['idle', 'ipp://office.example/ipp/print'],
                          'Hall_Ink': ['paused', 'usb://Example/Ink?serial=1']}}
def save(): json.dump(state, open(path, 'w'))
def fail(text): print(f'{tool}: {text}', file=sys.stderr); sys.exit(1)
printers = state['printers']
if tool != 'lpstat': print(tool, *args, file=open(calls, 'a'), flush=True)
if tool == 'lpstat':
    option = args[0]
    if option == '-r':
        down = os.path.exists(os.path.join(folder, 'print-down'))
        print('scheduler is not running' if down else 'scheduler is running')
    elif option == '-d':
        print(f"system default destination: {state['default']}")
    elif not printers and option in ('-p', '-v', '-a'):
        fail('No destinations added.')
    for name, (status, uri) in printers.items():
        if option == '-p':
            if status == 'paused': print(f'printer {name} disabled since Thu 24 Dec 2026 -\n\tPaused')
            else: print(f'printer {name} is idle.  enabled since Thu 24 Dec 2026')
        elif option == '-v': print(f'device for {name}: {uri}')
        elif option == '-a': print(f'{name} accepting requests since Thu 24 Dec 2026')
    if option == '-o':
        for job in state['jobs']: print(f'{job}   someone   48000   Thu 24 Dec 2026 10:12:00')
elif tool == 'lpoptions':
    options = state.setdefault('options', {'PageSize': 'A4', 'Duplex': 'None', 'ColorModel': 'RGB'})
    if args[0] == '-d': state['default'] = args[1]
    elif args[2] == '-o':
        key, value = args[3].split('=', 1); options[key] = value
    else:
        for key, values in [('PageSize', ['A4', 'Letter', 'Custom.WIDTHxHEIGHT']),
                            ('Duplex', ['None', 'DuplexNoTumble', 'DuplexTumble']),
                            ('ColorModel', ['RGB', 'Gray'])]:
            print(f'{key}/{key}: ' + ' '.join(('*' if v == options[key] else '') + v for v in values))
elif tool == 'cupsdisable': printers[args[0]][0] = 'paused'
elif tool == 'cupsenable': printers[args[0]][0] = 'idle'
elif tool == 'cancel': state['jobs'].remove(args[0])
elif tool == 'lpadmin':
    if args[0] == '-x':
        if args[1] == 'Hall_Ink': fail('Forbidden')
        del printers[args[1]]
    else: printers[args[1]] = ['idle', args[4]]
elif tool == 'lpinfo':
    print('Device: uri = ipp\n        info = Internet Printing\n'
          'Device: uri = dnssd://Example%20Color._ipp._tcp.local/\n        class = network\n'
          '        info = Example Color 300\n        device-id = MFG:Example;MDL:Color 300;\n'
          'Device: uri = ipp://office.example/ipp/print\n        class = network\n        info = Already added')
save()
