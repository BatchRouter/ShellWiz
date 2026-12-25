# Made-up colord, run by mock_base.py on the box's private bus.
CM='org.freedesktop.ColorManager'
ROOT='/org/freedesktop/ColorManager'
def path(p): return dbus.ObjectPath(p)
def paths(l): return dbus.Array([path(p) for p in l],signature='o')
profiles={}
class Profile(Obj): pass
def profile(n,title,file,kind='display-device'):
    p=ROOT+'/profiles/'+n
    profiles[file]=Profile(p,{CM+'.Profile':{'Title':title,'Filename':file,'Kind':kind,'Colorspace':'rgb'}})
    return p
class Device(Obj):
    def have(s): return list(s.props[CM+'.Device']['Profiles'])
    def now(s,l): s.put(CM+'.Device','Profiles',paths(l))
    @dbus.service.method(CM+'.Device',in_signature='so')
    def AddProfile(s,r,p): log('AddProfile',s.p,p); s.now(s.have()+[p])
    @dbus.service.method(CM+'.Device',in_signature='o')
    def RemoveProfile(s,p): log('RemoveProfile',s.p,p); s.now([x for x in s.have() if x!=p])
    @dbus.service.method(CM+'.Device',in_signature='o')
    def MakeProfileDefault(s,p): log('MakeProfileDefault',s.p,p); s.now([p]+[x for x in s.have() if x!=p])
def device(n,kind,vendor,model,have,embedded=False):
    p=ROOT+'/devices/'+n
    return Device(p,{CM+'.Device':{'Kind':kind,'Vendor':vendor,'Model':model,'Colorspace':'rgb','Embedded':embedded,'Profiles':paths(have)}})
standard=profile('srgb','Standard colors','/usr/share/color/icc/srgb.icc')
factory=profile('panel','Made for this display','/usr/share/color/icc/panel.icc')
profile('paper','Glossy paper','/usr/share/color/icc/paper.icc','output-device')
devices=[device('panel','display','Acme','Panel',[factory],True),device('desk','display','Acme','View 27',[standard,factory]),device('press','printer','Example','Printer 200',[])]
class Manager(dbus.service.Object):
    @dbus.service.method(CM,out_signature='ao')
    def GetDevices(s): return paths([d.p for d in devices])
    @dbus.service.method(CM,out_signature='ao')
    def GetProfiles(s): return paths([p.p for p in profiles.values()])
    @dbus.service.method(CM,in_signature='s',out_signature='o')
    def FindProfileByFilename(s,f):
        if f not in profiles: raise dbus.DBusException('not found')
        return path(profiles[f].p)
    @dbus.service.method(CM,in_signature='ssha{ss}',out_signature='o')
    def CreateProfileWithFd(s,i,scope,fd,values):
        fd=fd.take(); size=os.fstat(fd).st_size; os.close(fd)
        log('CreateProfileWithFd',scope,size,os.path.basename(values['Filename']))
        return path(profile('added','Studio',str(values['Filename'])))
n1=dbus.service.BusName(CM,bus); manager=Manager(bus,ROOT)
