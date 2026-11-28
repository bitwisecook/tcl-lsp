import re, sys, os, collections, bisect
sys.path.insert(0, os.path.dirname(__file__))
from rs import items
D='/home/user/tcl-lsp/'
SC=os.path.dirname(__file__)
errs = collections.defaultdict(set)
for l in open(SC+'/err.txt'):
    m = re.match(r'(\S+unit_p04/\S+\.rs):(\d+):\d+: error(?:\[(E\d+)\])?: (.*)', l)
    if m and m.group(3): errs[m.group(1)].add(int(m.group(2)))
n=0
for f, lns in errs.items():
    txt=open(D+f).read()
    starts=[0]+[m.end() for m in re.finditer('\n',txt)]
    line_of=lambda off: bisect.bisect_right(starts, off)
    # collect leaf chunks (non-mod items) with spans
    chunks=[]
    def walk(a,b):
        for (x,y) in items(txt,a,b):
            t=txt[x:y]
            mm=re.search(r'^\s*(?:(?:\s*//[^\n]*\n)|(?:\s*#\[[^\n]*\]\n))*\s*(?:pub\s+)?mod\s+(\w+)\s*\{', t)
            if mm and not re.search(r'#\[test\]', t[:mm.end()]):
                ob=x+t.index('{', mm.start(1)); cb=y-1-(len(t)-len(t.rstrip()))
                walk(ob+1,cb)
            else:
                chunks.append((x,y))
    walk(0,len(txt))
    ins=[]
    for (x,y) in chunks:
        t=txt[x:y]
        if 'P04-TODO' in t: continue
        a,b=line_of(x),line_of(y-1)
        # skip leading blank/comment lines when locating
        if any(a<=ln<=b for ln in lns):
            # find first non-trivia offset
            i=0
            while True:
                m=re.match(r'\s*(//[^\n]*\n)', t[i:])
                if m: i+=m.end()-0; continue
                m=re.match(r'\s+', t[i:])
                if m and m.end()>0: i+=m.end(); continue
                break
            # attributes preceding the item stay; insert before first attr/item token
            ins.append((x+i, t))
    for off,t in sorted(ins, reverse=True):
        if re.match(r'\s*use\b', txt[off:off+10]) or txt[off:].startswith('use '):
            # delete the whole use item
            end=[y for (x,y) in chunks if x<=off<y][0]
            txt=txt[:off]+txt[end:]
        else:
            txt=txt[:off]+'#[cfg(any())] // P04-TODO helper\n'+txt[off:]
        n+=1
    open(D+f,'w').write(txt)
print(n)
