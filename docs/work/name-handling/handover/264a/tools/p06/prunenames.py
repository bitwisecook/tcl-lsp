import json,os,sys
sys.path.insert(0,os.path.dirname(os.path.abspath(__file__)))
import rsitems
ROOT='/home/user/tcl-lsp/'
pend=json.load(open(sys.argv[1]))
n=0
for f,names in pend.items():
    if not os.path.exists(ROOT+f): continue
    text=open(ROOT+f).read(); out=[]
    for s,e,t in rsitems.items(text):
        tn=rsitems.test_name(t)
        if tn and tn in names: n+=1; continue
        out.append(t)
    open(ROOT+f,'w').write(''.join(out))
print('pruned',n)
