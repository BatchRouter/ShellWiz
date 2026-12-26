# Made-up fingerprint service, next to the made-up accounts. No real reader is
# ever touched. A case says what the finger does by writing into $T/finger:
# one status on each line, taken up one at a time.
exec(open(os.path.join(os.environ['T'],'mock_accounts.py')).read())
F='net.reactivated.Fprint'; FM,FD=F+'.Manager',F+'.Device'; FROOT='/net/reactivated/Fprint'
class NoPrints(dbus.DBusException): _dbus_error_name=F+'.Error.NoEnrolledPrints'
class Reader(Obj):
    saved=[]; running=None; finger=''; claimed=False
    @dbus.service.method(FD,in_signature='s',out_signature='as')
    def ListEnrolledFingers(s,user):
        if not s.saved: raise NoPrints('none')
        return s.saved
    @dbus.service.method(FD,in_signature='s')
    def Claim(s,user): log('Claim'); s.claimed=True
    @dbus.service.method(FD)
    def Release(s): log('Release'); s.claimed=False; s.running=None
    @dbus.service.method(FD,in_signature='s')
    def EnrollStart(s,finger): log('EnrollStart',finger); s.running='enroll'; s.finger=finger
    @dbus.service.method(FD)
    def EnrollStop(s): log('EnrollStop'); s.running=None
    @dbus.service.method(FD,in_signature='s')
    def VerifyStart(s,finger): log('VerifyStart',finger); s.running='verify'
    @dbus.service.method(FD)
    def VerifyStop(s): log('VerifyStop'); s.running=None
    @dbus.service.method(FD,in_signature='s')
    def DeleteEnrolledFinger(s,finger): log('DeleteEnrolledFinger',finger); s.saved.remove(finger)
    @dbus.service.signal(FD,signature='sb')
    def EnrollStatus(s,result,done): pass
    @dbus.service.signal(FD,signature='sb')
    def VerifyStatus(s,result,done): pass
reader=Reader(FROOT+'/Device/0',{FD:{'name':'Made-up reader','num-enroll-stages':dbus.Int32(5),'scan-type':'press'}})
class Fprint(Obj):
    @dbus.service.method(FM,out_signature='ao')
    def GetDevices(s): return dbus.Array([dbus.ObjectPath(reader.p)],signature='o')
def touch():
    name=os.path.join(os.environ['T'],'finger')
    if reader.running and os.path.exists(name):
        lines=open(name).read().split()
        if lines:
            status,rest=lines[0],lines[1:]
            open(name,'w').write('\n'.join(rest))
            log(status)
            if reader.running=='enroll':
                done=status not in ('enroll-stage-passed','enroll-finger-not-centered','enroll-remove-and-retry','enroll-retry-scan')
                if status=='enroll-completed': reader.saved.append(reader.finger)
                reader.EnrollStatus(status,done)
            else: reader.VerifyStatus(status,status in ('verify-match','verify-no-match'))
    return True
GLib.timeout_add(400,touch)
n3=dbus.service.BusName(F,bus); Fprint(FROOT+'/Manager',{})
