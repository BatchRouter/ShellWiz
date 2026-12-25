# Made-up permission store of the portals, on the box's private session bus.
S='org.freedesktop.impl.portal.PermissionStore'
class NotFound(dbus.DBusException): _dbus_error_name='org.freedesktop.portal.Error.NotFound'
session=dbus.bus.BusConnection(os.environ['DBUS_SESSION_BUS_ADDRESS'])
tables={('devices','camera'):{'org.example.Chat':['yes'],'org.example.Stubborn':['no']},
    ('devices','microphone'):{'org.example.Chat':['yes']},
    ('location','location'):{'org.example.Maps':['EXACT','1797033600']},
    ('notifications','notification'):{'org.example.Chat':['yes'],'':['yes']},
    ('background','background'):{'org.example.Maps':['ask']}}
class Store(dbus.service.Object):
    def __init__(s): super().__init__(session,'/org/freedesktop/impl/portal/PermissionStore')
    @dbus.service.method(S,in_signature='ss',out_signature='a{sas}v')
    def Lookup(s,table,id):
        if (table,id) not in tables: raise NotFound('No entry')
        return dbus.Dictionary(tables[table,id],signature='sas'),dbus.Byte(0,variant_level=1)
    @dbus.service.method(S,in_signature='sbssas')
    def SetPermission(s,table,create,id,app,perms):
        log('SetPermission',table,id,app,[str(p) for p in perms])
        if app=='org.example.Stubborn': raise Denied('Refused')
        tables.setdefault((str(table),str(id)),{})[str(app)]=[str(p) for p in perms]
keep=(dbus.service.BusName(S,session),Store())
