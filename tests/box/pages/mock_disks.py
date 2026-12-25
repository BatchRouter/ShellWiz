# Made-up UDisks, run by mock_base.py on the box's private bus. All drives,
# names and numbers are invented. Passwords are never logged.
OM='org.freedesktop.DBus.ObjectManager'
U='org.freedesktop.UDisks2.'
BLOCK,FILES,CRYPT,DRIVE=U+'Block',U+'Filesystem',U+'Encrypted',U+'Drive'
PART,TABLE,LOOP,SWAP=U+'Partition',U+'PartitionTable',U+'Loop',U+'Swapspace'
ROOT='/org/freedesktop/UDisks2'
objects={}
class Busy(dbus.DBusException): _dbus_error_name=U+'Error.DeviceBusy'
class Failed(dbus.DBusException): _dbus_error_name=U+'Error.Failed'
def path(p): return dbus.ObjectPath(p)
def raw(t): return dbus.Array([dbus.Byte(b) for b in t.encode()+b'\0'],signature='y')
def raws(ts): return dbus.Array([raw(t) for t in ts],signature='ay')
def b(n): return ROOT+'/block_devices/'+n.replace('-','_2d')
def d(n): return ROOT+'/drives/'+n
def table(v): return dbus.Dictionary(v,signature='sv')

class Manager(dbus.service.Object):
    @dbus.service.method(OM,out_signature='a{oa{sa{sv}}}')
    def GetManagedObjects(s):
        return {path(p):{i:table(v) for i,v in o.props.items()} for p,o in objects.items()}
    @dbus.service.signal(OM,signature='oa{sa{sv}}')
    def InterfacesAdded(s,p,i): pass
    @dbus.service.signal(OM,signature='oas')
    def InterfacesRemoved(s,p,i): pass
    @dbus.service.method('org.mock.Control')
    def Unplug(s):
        log('Unplug'); gone(b('sdb1')); gone(b('sdb')); gone(d('Stick'))
    @dbus.service.method('org.mock.Control')
    def Swap(s):
        log('Swap'); objects[d('Stick')].put(DRIVE,'Serial','another')

def gone(p):
    o=objects.pop(p); manager.InterfacesRemoved(path(p),list(o.props)); o.remove_from_connection()

class Thing(Obj):
    def set(s,i,k,v): s.put(i,k,v)
    @dbus.service.method(FILES,in_signature='a{sv}',out_signature='s')
    def Mount(s,o):
        log('Mount',s.p); at='/media/user/'+(str(s.props[BLOCK]['IdLabel']) or 'disk')
        s.set(FILES,'MountPoints',raws([at])); return at
    @dbus.service.method(FILES,in_signature='a{sv}')
    def Unmount(s,o):
        log('Unmount',s.p)
        if s.p==b('sdb1') and not getattr(s,'tried',False):
            s.tried=True; raise Busy('Error unmounting: target is busy')
        if not s.props[FILES]['MountPoints']: log('Refused, not mounted'); raise Failed('Not mounted')
        s.set(FILES,'MountPoints',raws([]))
        info=os.path.join(os.environ['T'],'diskroot/proc/self/mountinfo')
        lines=[l for l in open(info) if not l.rstrip().endswith(s.p.rsplit('/',1)[1]+' rw')]
        open(info,'w').writelines(lines)
    @dbus.service.method(FILES,in_signature='sa{sv}')
    def SetLabel(s,label,o):
        log('SetLabel',s.p,label); s.set(BLOCK,'IdLabel',str(label))
    @dbus.service.method(BLOCK,in_signature='sa{sv}')
    def Format(s,kind,o):
        log('Format',s.p,kind,*sorted(o))
    @dbus.service.method(TABLE,in_signature='ttssa{sv}sa{sv}',out_signature='o')
    def CreatePartitionAndFormat(s,offset,size,kind,name,o,fs,fo):
        log('CreatePartitionAndFormat',s.p,kind,fs,*sorted(fo)); return path(s.p+'1')
    @dbus.service.method(CRYPT,in_signature='sa{sv}',out_signature='o')
    def Unlock(s,password,o):
        ok=password=='open sesame'
        log('Unlock',s.p,'right' if ok else 'wrong')
        if not ok: raise Failed('Failed to activate device: No key available with this passphrase')
        new=block('dm-3',253,3,61e9,'filesystem','ext4',label='Secrets',files=[],crypto=s.p)
        manager.InterfacesAdded(path(new),{i:table(v) for i,v in objects[new].props.items()})
        s.set(CRYPT,'CleartextDevice',path(new)); return path(new)
    @dbus.service.method(CRYPT,in_signature='a{sv}')
    def Lock(s,o):
        log('Lock',s.p); gone(b('dm-3')); s.set(CRYPT,'CleartextDevice',path('/'))
    @dbus.service.method(DRIVE,in_signature='a{sv}')
    def PowerOff(s,o):
        log('PowerOff',s.p)
        for p in [p for p,o in objects.items() if o.props.get(BLOCK,{}).get('Drive')==s.p]: gone(p)
        gone(s.p)
    @dbus.service.method(DRIVE,in_signature='a{sv}')
    def Eject(s,o): log('Eject',s.p)
    @dbus.service.method(LOOP,in_signature='a{sv}')
    def Delete(s,o): log('Delete',s.p); gone(s.p)
    @dbus.service.method(U+'Drive.Ata',in_signature='sa{sv}')
    def SmartSelftestStart(s,kind,o):
        log('SmartSelftestStart',s.p,kind)
        s.set(U+'Drive.Ata','SmartSelftestPercentRemaining',dbus.Int32(90))
        s.set(U+'Drive.Ata','SmartSelftestStatus','inprogress')
    @dbus.service.method(BLOCK,in_signature='(sa{sv})a{sv}')
    def AddConfigurationItem(s,item,o):
        kind,details=item
        log('AddConfigurationItem',s.p,kind,bytes(details['dir']).rstrip(b'\0').decode(),
            bytes(details['opts']).rstrip(b'\0').decode())
        s.set(BLOCK,'Configuration',dbus.Array([(kind,details)],signature='(sa{sv})'))
    @dbus.service.method(BLOCK,in_signature='(sa{sv})a{sv}')
    def RemoveConfigurationItem(s,item,o):
        log('RemoveConfigurationItem',s.p,item[0])
        s.set(BLOCK,'Configuration',dbus.Array([],signature='(sa{sv})'))

def add(p,props):
    objects[p]=Thing(p,props); return p

def block(name,major,minor,size,usage,kind,label='',drive=None,part=None,table_of=None,files=None,
          crypto=None,opened=None,mounted=(),swap=False,backing=None,has_table=False,hidden=False):
    values={'Device':raw('/dev/'+name),'Symlinks':raws(['/dev/mapper/vg-root'] if name=='dm-1' else []),
        'DeviceNumber':dbus.UInt64(major*256+minor),'Size':dbus.UInt64(int(size)),
        'IdUsage':usage,'IdType':kind,'IdLabel':label,'IdUUID':'0000-'+name,
        'Drive':path(d(drive) if drive else '/'),'CryptoBackingDevice':path(crypto or '/'),
        'HintIgnore':hidden,'Configuration':dbus.Array([],signature='(sa{sv})')}
    props={BLOCK:values}
    if part: props[PART]={'Number':dbus.UInt32(part),'Table':path(b(table_of)),'IsContainer':False}
    if has_table: props[TABLE]={'Type':'gpt'}
    if files is not None: props[FILES]={'MountPoints':raws(mounted)}
    if usage=='crypto': props[CRYPT]={'CleartextDevice':path(b(opened) if opened else '/')}
    if swap: props[SWAP]={'Active':True}
    if backing: props[LOOP]={'BackingFile':raw(backing)}
    return add(b(name),props)

def drive(key,vendor,model,size,bus_name,off=False,ata=None,nvme=None):
    props={DRIVE:{'Vendor':vendor,'Model':model,'Serial':'serial-'+key,'WWN':'','Size':dbus.UInt64(int(size)),
        'ConnectionBus':bus_name,'Media':'','MediaCompatibility':dbus.Array([],signature='s'),
        'TimeMediaDetected':dbus.UInt64(1),'CanPowerOff':off,'Ejectable':off}}
    if ata:
        props[U+'Drive.Ata']={'SmartSupported':True,'SmartEnabled':True,'SmartUpdated':dbus.UInt64(1),
            'SmartFailing':ata=='failing','SmartTemperature':dbus.Double(307.15),
            'SmartPowerOnSeconds':dbus.UInt64(12000*3600),'SmartSelftestStatus':'success',
            'SmartSelftestPercentRemaining':dbus.Int32(0)}
    if nvme:
        props[U+'NVMe.Controller']={'SmartUpdated':dbus.UInt64(1),'SmartCriticalWarning':dbus.Array([],signature='s'),
            'SmartPowerOnHours':dbus.UInt64(3100),'SmartTemperature':dbus.UInt16(311),
            'SmartSelftestStatus':'success','SmartSelftestPercentRemaining':dbus.Int32(-1)}
    add(d(key),props)

name=dbus.service.BusName('org.freedesktop.UDisks2',bus)
manager=Manager(bus,ROOT)
drive('Inside','','Example SSD',256e9,'',nvme=True)
block('nvme0n1',259,0,256e9,'','',drive='Inside',has_table=True)
block('nvme0n1p1',259,1,512e6,'filesystem','vfat',drive='Inside',part=1,table_of='nvme0n1',files=[],mounted=['/boot/efi'],hidden=True)
block('nvme0n1p2',259,2,1.8e9,'filesystem','ext4',drive='Inside',part=2,table_of='nvme0n1',files=[],mounted=['/boot'])
block('nvme0n1p3',259,3,253e9,'crypto','crypto_LUKS',drive='Inside',part=3,table_of='nvme0n1',opened='dm-0')
block('dm-0',253,0,253e9,'raid','LVM2_member',crypto=b('nvme0n1p3'))
block('dm-1',253,1,251e9,'filesystem','ext4',label='system',files=[],mounted=['/'])
block('dm-2',253,2,2e9,'other','swap',swap=True)
drive('Data','Example','Hard Disk',2e12,'ata',ata='fine')
block('sda',8,0,2e12,'','',drive='Data',has_table=True)
block('sda1',8,1,2e12,'filesystem','ext4',label='Data',drive='Data',part=1,table_of='sda',files=[])
drive('Stick','Example','Stick',32e9,'usb',off=True)
block('sdb',8,16,32e9,'','',drive='Stick',has_table=True)
block('sdb1',8,17,31.9e9,'filesystem','exfat',label='HOLIDAY',drive='Stick',part=1,table_of='sdb',files=[],mounted=['/media/user/HOLIDAY'])
drive('Spare','Example','Key',64e9,'usb',off=True)
block('sdc',8,32,64e9,'','',drive='Spare',has_table=True)
block('sdc1',8,33,61e9,'crypto','crypto_LUKS',drive='Spare',part=1,table_of='sdc')
block('loop0',7,0,3e9,'filesystem','iso9660',label='Installer',files=[],backing='/home/user/Downloads/installer.iso')
