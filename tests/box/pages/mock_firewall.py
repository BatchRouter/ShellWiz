if os.environ.get('PAGE')=='firewall' and os.path.exists(os.path.join(os.path.dirname(os.path.abspath(__file__)),'firewalld.on')):
    n3=dbus.service.BusName('org.fedoraproject.FirewallD1',bus)
