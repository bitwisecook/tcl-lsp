# python3 r.py BUILD: rename each method at its definition; the program must print the same afterwards, or the rename must be refused
from progs import *
import collections
sys.path.insert(0,HERE+'/../wlsp');import lsp
b=sys.argv[1]
T=B+'tclsh8.6'
def run(t):
    open(W+'/run.tcl','w').write(t);p=subprocess.run([T,W+'/run.tcl'],capture_output=True,text=True,timeout=20);return p.stdout,p.returncode
c=collections.Counter();bad=[]
R='/tmp/steward-wret-w';os.makedirs(R,exist_ok=True);s=lsp.S(b,R);n=0
for k,t in P.items():
    o=run(t)
    for cl in 'AB':
        for m in ('m','ab'):
            name=cl.lower() if m=='ab' else 'm'
            q=re.search(r'class create %s \{.*?method (%s) \{\} \{return %s'%(cl,name,cl),t)
            if not q:c['no']+=1;continue
            n+=1;f=f'q{n}.tcl';s.open(f,t);s.settle(f)
            e=s.rq('textDocument/rename',{'textDocument':{'uri':s.u(f)},'position':lsp.pos(t,q.start(1)),'newName':'fresh'})
            s.nt('textDocument/didClose',{'textDocument':{'uri':s.u(f)}})
            if not e or 'error' in e or 'timeout' in e or 'dead' in e:c['refused']+=1;continue
            g=run(lsp.apply({f:t},e,s)[f])
            if g==o:c['same']+=1
            else:c['WRONG']+=1;bad.append(f'{k}:{cl}.{name}')
s.close();print(b,dict(c));print(' '.join(bad))
