import json,sys
sys.path.insert(0,'/tmp/claude-0/-home-user-tcl-lsp/1185aa13-9700-5c16-a6f1-66cc96ab794e/scratchpad/p05')
import rsitems
S='/tmp/claude-0/-home-user-tcl-lsp/1185aa13-9700-5c16-a6f1-66cc96ab794e/scratchpad/p05'
pend=json.load(open(S+'/pending.json'))
em=json.load(open(S+'/errmap1.json'))
for f in sys.argv[1:]:
    key='rust/tcl-compiler-it/tests/it_2/unit_p05/'+f
    t=open(S+'/full/'+f).read()
    hel=set(em[key]['badhelpers'])
    for s,e,x in rsitems.items(t):
        tn=rsitems.test_name(x); k,n=rsitems.item_name(x)
        if tn in pend.get(key,[]) or (not tn and n in hel):
            errs=sorted(set(m[:70] for m in em[key]['broken'].get(tn,{}).get('errs',[])))
            print('=====',f,tn or n, errs); print(x.strip('\n'))
