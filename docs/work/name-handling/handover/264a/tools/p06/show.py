import json,sys,os
sys.path.insert(0,os.path.dirname(os.path.abspath(__file__)))
import rsitems
S=os.path.dirname(os.path.abspath(__file__))
pend=json.load(open(S+'/pending_v1.json'))
f=sys.argv[1]; key='rust/tcl-compiler-it/tests/p06_draft/unit_p06/'+f
t=open(S+'/full/'+f).read()
only=set(sys.argv[2:])
for s,e,x in rsitems.items(t):
    tn=rsitems.test_name(x)
    if tn and tn in pend.get(key,[]) and (not only or tn in only):
        print('=====',tn); print(x.strip('\n'))
    elif not tn and '-h' in only: print(x.strip('\n')[:3000])
