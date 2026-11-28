import json,sys,os
S=os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0,S)
import rsitems
pend=json.load(open(S+'/pending.json'))
em=json.load(open(S+'/errmap1.json'))
em2=json.load(open(S+'/errmap.json'))
P='rust/tcl-compiler-it/tests/p07_draft/unit_p07/'
for f in sys.argv[1:]:
    key=P+f
    t=open(S+'/full/'+f).read()
    e=em.get(key) or em2.get(key)
    hel=set(e['badhelpers']) if e else set()
    for s,_,x in rsitems.items(t):
        tn=rsitems.test_name(x); k,n=rsitems.item_name(x)
        if tn in pend.get(key,[]) or (not tn and n in hel and k!='use'):
            errs=sorted(set(m[:90] for m in (e['broken'].get(tn,{}).get('errs',[]) if e else [])))
            print('=====',f,tn or n, errs); print(x.strip('\n'))
