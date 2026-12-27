# The made-up network service of the Network page, whose connections have names.
exec(open(os.path.join(os.path.dirname(os.path.abspath(sys.argv[0])),'mock_network.py')).read())
for connection in active.values(): connection.props[AC]['Id']='Home'
