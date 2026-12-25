# Pretend AccountsService and logind. The name "Refused" is refused.
A='org.freedesktop.Accounts'; U=A+'.User'; L='org.freedesktop.login1'; M=L+'.Manager'
ME=os.getuid(); users={}
def path(uid): return '/org/freedesktop/Accounts/User%d'%uid
class User(Obj):
    def __init__(s,uid,name,real,kind):
        super().__init__(path(uid),{U:{'Uid':dbus.UInt64(uid),'UserName':name,'RealName':real,'AccountType':dbus.Int32(kind),'HomeDirectory':'/home/'+name,
            'LocalAccount':True,'Locked':False,'SystemAccount':False,'AutomaticLogin':False,'PasswordMode':dbus.Int32(0),'IconFile':'/usr/share/cinnamon/faces/0_chess.jpg'}})
        users[uid]=s
    def change(s,what,key,v):
        log(what,s.props[U]['UserName'],v); s.put(U,key,v)
    @dbus.service.method(U,in_signature='s')
    def SetRealName(s,v):
        if v.lower()=='refused': log('refused name'); raise Denied('Access denied')
        s.change('SetRealName','RealName',v)
    @dbus.service.method(U,in_signature='i')
    def SetAccountType(s,v): s.change('SetAccountType','AccountType',v)
    @dbus.service.method(U,in_signature='b')
    def SetAutomaticLogin(s,v): s.change('SetAutomaticLogin','AutomaticLogin',v)
    @dbus.service.method(U,in_signature='s')
    def SetIconFile(s,v): s.change('SetIconFile','IconFile',v)
    @dbus.service.method(U,in_signature='i')
    def SetPasswordMode(s,v): s.change('SetPasswordMode','PasswordMode',v)
class Accounts(Obj):
    @dbus.service.method(A,out_signature='ao')
    def ListCachedUsers(s): return [dbus.ObjectPath(path(u)) for u in users]
    @dbus.service.method(A,in_signature='x',out_signature='o')
    def FindUserById(s,uid): return dbus.ObjectPath(path(int(uid)))
    @dbus.service.method(A,in_signature='ssi',out_signature='o')
    def CreateUser(s,name,real,kind):
        log('CreateUser',name,real,kind); User(3000+len(users),name,real,kind); return dbus.ObjectPath(path(3000+len(users)-1))
    @dbus.service.method(A,in_signature='xb')
    def DeleteUser(s,uid,files):
        log('DeleteUser',users[int(uid)].props[U]['UserName'],'files',bool(files))
        users.pop(int(uid)).remove_from_connection()
class Logind(Obj):
    @dbus.service.method(M,out_signature='a(uso)')
    def ListUsers(s): return [(dbus.UInt32(ME),'tester',dbus.ObjectPath('/org/freedesktop/login1/user/_1'))]
if not os.environ.get('MISSING'):
  n1=dbus.service.BusName(A,bus); Accounts('/org/freedesktop/Accounts',{})
  User(ME,'tester','Test Person',1); User(2001,'bo','Bo Berg',0)
n2=dbus.service.BusName(L,bus); Logind('/org/freedesktop/login1',{})
