import sys,pickle; from b import *
r=[x for f in sys.argv[2:] for x in pickle.load(open(f,'rb'))]
n=0
for x in r:
    if not ok(x,'k9') and (ok(x,'k7') or sys.argv[1]=='all'):
        sh(x)
