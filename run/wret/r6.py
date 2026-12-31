# python3 r6.py BUILD...: rename at the mark | in progs6
import os,re,sys,collections,subprocess
H=os.path.dirname(os.path.abspath(__file__));sys.path[:0]=[H,H+'/../wlsp'];import lsp;from progs6 import P
os.chdir(H+'/../wlsp');T='/tmp/steward-sets/bin/tclsh8.6'
def run(t):
    f='/tmp/steward-r6-run.tcl';open(f,'w').write(t);p=subprocess.run([T,f],capture_output=True,text=True,timeout=20);return p.stdout,p.returncode
for b in sys.argv[1:]:
    R='/tmp/steward-r6-'+b;os.makedirs(R,exist_ok=True);s=lsp.S(b,R);c=collections.Counter();l=collections.defaultdict(list);n=0
    for k,m in P.items():
        i=m.index('|');t=m[:i]+m[i+1:];o=run(t);n+=1;f=f'q{n}.tcl';s.open(f,t);s.settle(f)
        e=s.rq('textDocument/rename',{'textDocument':{'uri':s.u(f)},'position':lsp.pos(t,i),'newName':'fresh'});s.nt('textDocument/didClose',{'textDocument':{'uri':s.u(f)}})
        if o[1]:r='badprog'
        elif not e or 'error' in e or 'timeout' in e or 'dead' in e:r='refused'
        else:r='same' if run(lsp.apply({f:t},e,s)[f])==o else 'WRONG'
        g=k.split('.')[0];c[g,r]+=1;l[r].append(k)
    s.close();print(b,dict(c))
    print('  WRONG',l['WRONG'],'bad',l['badprog']);print('  refused plain',[k for k in l['refused'] if k[:2] in('V.','F.')])
