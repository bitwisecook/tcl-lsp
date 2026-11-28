import sys,re,json,os
sys.path.insert(0,os.path.dirname(os.path.abspath(__file__)))
import rsitems
from trim import trim_test
S=os.path.dirname(os.path.abspath(__file__))
em=json.load(open(S+'/errmap1.json'))
def idents(errs):
    out=set()
    for e in errs:
        for m in re.finditer(r"(?:method|field|type|function|enum|module|struct|associated function|value)(?:, tuple struct or tuple variant)? `(\w+)`",e):
            out.add(m.group(1))
    return out
def plan(f, maxerr=2):
    key='rust/tcl-compiler-it/tests/p07_draft/unit_p07/'+f
    r=em[key]; res={}
    t=open(S+'/full/'+f).read()
    items={rsitems.test_name(x):x for s,e,x in rsitems.items(t) if rsitems.test_name(x)}
    for tn,d in r['broken'].items():
        if d['helpers'] or len(d['errs'])>maxerr: continue
        ids=idents(d['errs'])
        new=trim_test(items[tn],sorted(ids))
        res[tn]=(sorted(ids), new.count('assert'), items[tn].count('assert'))
    return res
if __name__=='__main__':
    for f in sys.argv[1:]:
        for tn,v in plan(f).items(): print(f, tn, v)
