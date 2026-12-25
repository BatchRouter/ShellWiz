# The same made-up network as the network case. `mock_base.py` runs this file.
exec(open(os.path.join(os.path.dirname(extra), 'mock_network.py')).read())
# Airplane mode that does not turn off again, to see what is said then.
class Stuck(dict):
    def __setitem__(s, k, v):
        if k == 'AirplaneMode' and not v: raise Exception('stuck')
        dict.__setitem__(s, k, v)
rf[1].p = Stuck(rf[1].p)
