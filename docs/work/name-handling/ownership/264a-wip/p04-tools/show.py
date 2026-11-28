import re,sys,os
sys.path.insert(0,os.path.dirname(os.path.abspath(__file__)))
from rs import items
D='/home/user/tcl-lsp/rust/tcl-compiler-it/tests/it_5/unit_p04/'
f=sys.argv[1]; maxl=int(sys.argv[2]) if len(sys.argv)>2 else 14
txt=open(D+f).read()
def walk(a,b):
    for (x,y) in items(txt,a,b):
        t=txt[x:y]
        mm=re.search(r'^\s*(?:(?:\s*//[^\n]*\n)|(?:\s*#\[[^\n]*\]\n))*\s*(?:pub\s+)?mod\s+(\w+)\s*\{', t)
        if mm and '#[test]' not in t[:mm.end()]:
            ob=x+t.index('{', mm.start(1)); cb=y-1-(len(t)-len(t.rstrip())); walk(ob+1,cb); continue
        if 'P04-TODO' in t:
            lines=[l for l in t.strip('\n').split('\n')]
            print('-----', len(lines),'lines'); print('\n'.join(lines[:maxl]))
walk(0,len(txt))
