#!/usr/bin/python3 -I
"""Pretend timedated and BlueZ on a private system bus. Logs every change to argv[1]."""
import sys, os, dbus, dbus.service, dbus.mainloop.glib
from gi.repository import GLib
log=lambda *a: print(*a, file=open(sys.argv[1],'a'), flush=True)
dbus.mainloop.glib.DBusGMainLoop(set_as_default=True)
bus=dbus.bus.BusConnection(os.environ['DBUS_SYSTEM_BUS_ADDRESS'])
PR='org.freedesktop.DBus.Properties'
class Denied(dbus.DBusException): _dbus_error_name='org.freedesktop.DBus.Error.AccessDenied'
class Obj(dbus.service.Object):
    def __init__(s,path,props): s.props=props; s.p=path; super().__init__(bus,path)
    @dbus.service.method(PR,in_signature='s',out_signature='a{sv}')
    def GetAll(s,i): return dbus.Dictionary(s.props.get(i,{}),signature='sv')
    @dbus.service.method(PR,in_signature='ss',out_signature='v')
    def Get(s,i,k): return s.props[i][k]
    @dbus.service.method(PR,in_signature='ssv')
    def Set(s,i,k,v): log('set',s.p,k,v); s.put(i,k,v)
    @dbus.service.signal(PR,signature='sa{sv}as')
    def PropertiesChanged(s,i,c,x): pass
    def put(s,i,k,v): s.props[i][k]=v; s.PropertiesChanged(i,dbus.Dictionary({k:v},signature='sv'),dbus.Array([],signature='s'))
T='org.freedesktop.timedate1'
class Clock(Obj):
    @dbus.service.method(T,out_signature='as')
    def ListTimezones(s): return open('/usr/share/zoneinfo/tzdata.zi').read() and ['Europe/Stockholm','Europe/Paris','America/New_York','America/North_Dakota/New_Salem','Asia/Tokyo','Asia/New_Delhi','UTC']
    @dbus.service.method(T,in_signature='bb')
    def SetNTP(s,on,ask):
        log('SetNTP',bool(on),bool(ask)); s.put(T,'NTP',on); s.put(T,'NTPSynchronized',on)
    @dbus.service.method(T,in_signature='sb')
    def SetTimezone(s,z,ask):
        log('SetTimezone',z,bool(ask))
        if z=='Asia/Tokyo': raise Denied('Access denied')
        s.put(T,'Timezone',z)
    @dbus.service.method(T,in_signature='xbb')
    def SetTime(s,t,rel,ask):
        import time; log('SetTime',time.strftime('%F %T',time.localtime(t//1000000)),bool(rel),bool(ask))
if os.environ.get('PAGE')=='date_time':
    n1=dbus.service.BusName(T,bus); Clock('/org/freedesktop/timedate1',{T:{'Timezone':'Europe/Stockholm','NTP':True,'CanNTP':True,'NTPSynchronized':True}})
extra=os.path.join(os.path.dirname(os.path.abspath(__file__)),'mock_'+os.environ.get('PAGE','')+'.py')
if os.path.exists(extra): exec(open(extra).read())
log('ready'); GLib.MainLoop().run()
