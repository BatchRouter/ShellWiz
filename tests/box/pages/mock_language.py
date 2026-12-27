# Pretend account and locale services. Canadian English is refused.
A='org.freedesktop.Accounts'; U=A+'.User'; L='org.freedesktop.locale1'
class Accounts(Obj):
    @dbus.service.method(A,in_signature='x',out_signature='o')
    def FindUserById(s,uid): return dbus.ObjectPath('/org/freedesktop/Accounts/User1000')
class User(Obj):
    @dbus.service.method(U,in_signature='s')
    def SetLanguage(s,v):
        log('SetLanguage',v)
        if v.startswith('en_CA'): raise Denied('Access denied')
    @dbus.service.method(U,in_signature='s')
    def SetFormatsLocale(s,v): log('SetFormatsLocale',v)
class Localed(Obj):
    @dbus.service.method(L,in_signature='asb')
    def SetLocale(s,v,ask):
        log('SetLocale',' '.join(v),bool(ask))
        s.put(L,'Locale',dbus.Array(v,signature='s'))
n1=dbus.service.BusName(A,bus); Accounts('/org/freedesktop/Accounts',{}); User('/org/freedesktop/Accounts/User1000',{})
n2=dbus.service.BusName(L,bus); Localed('/org/freedesktop/locale1',{L:{'Locale':dbus.Array(['LANG=en_US.UTF-8','LC_COLLATE=C'],signature='s')}})
