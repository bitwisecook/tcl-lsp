import re, sys, os, collections
sys.path.insert(0, os.path.dirname(__file__))
from rs import items
D='/home/user/tcl-lsp/'
SC=os.path.dirname(__file__)
errs = collections.defaultdict(list)
for l in open(SC+'/err.txt'):
    m = re.match(r'(\S+unit_p04/\S+\.rs):(\d+):\d+: error\[(E\d+)\]: (.*)', l)
    if m: errs[m.group(1)].append((int(m.group(2)), m.group(3), m.group(4)[:150]))
tot=bad=0
res = {}
for f, es in sorted(errs.items()):
    txt = open(D+f).read()
    # line offsets
    starts=[0]
    for mm in re.finditer('\n', txt): starts.append(mm.end())
    def walk(a,b,path,acc):
        for (x,y) in items(txt,a,b):
            t=txt[x:y]
            m=re.search(r'#\[test\]\s*(?:#\[[^\n]*\]\s*)*(?:pub\s+)?fn\s+(\w+)', t)
            if m:
                acc.append((m.group(1), x, y))
            else:
                mm=re.search(r'\bmod\s+(\w+)\s*\{', t)
                if mm and not t.lstrip().startswith('//') :
                    ob=x+t.index('{', mm.start()); cb=y-1-(len(t)-len(t.rstrip()))
                    walk(ob+1, cb, path+[mm.group(1)], acc)
    acc=[]; walk(0,len(txt),[],acc)
    def line_of(off):
        import bisect
        return bisect.bisect_right(starts, off)
    bt = collections.defaultdict(list)
    other = []
    for (ln,code,msg) in es:
        hit=None
        for (n,x,y) in acc:
            if line_of(x) <= ln <= line_of(y-1): hit=n
        if hit: bt[hit].append((ln,code,msg))
        else: other.append((ln,code,msg))
    res[f]=(len(acc), bt, other)
    print(os.path.basename(f), 'tests', len(acc), 'bad', len(bt), 'nontest-errs', len(other))
    tot+=len(acc); bad+=len(bt)
print(tot,bad)
import json
json.dump({f:(a,{k:v for k,v in bt.items()},o) for f,(a,bt,o) in res.items()}, open(SC+'/bad.json','w'))
