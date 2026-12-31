"""Compare programs before and after `tcl opt` (default and --profile full).
usage: replay.py {names|doubles} TCLLIB BINARY...   (tclsh8.4 ... tclsh9.1 on PATH)"""
import itertools,os,subprocess,sys,tempfile
from concurrent.futures import ThreadPoolExecutor as T
kind,lib,bins=sys.argv[1],sys.argv[2],sys.argv[3:]
P=[]
if kind=='names':
    V=('8.4',) if lib.endswith('lib84') else ('8.5','8.6','9.0','9.1'); pre=f'lappend auto_path {lib}\n'
    calls=[('htmlparse','htmlparse::parse -cmd list -incvar %s {<b>x</b>}','4'),
           ('struct::list','struct::list shift %s','{a b c}'),
           ('cmdline','cmdline::getopt %s {v} opt val','{-v file}')]
    names=['set which total\n','set which [list total]\n','array set w {k total}\n','foreach which {total} {}\n','set which tot; append which al\n']
    for (pkg,call,val),(i,nm) in itertools.product(calls,enumerate(names)):
        word='$w(k)' if 'array' in nm else '$which'
        c=call%word
        for tail in ('puts $total','puts $total; set total 9; puts $total','set r $total; puts <$r>'):
            body=f'set total {val}\n{nm}{c}\n{tail}\n'
            P.append((f'{pkg}/{i}/top',f'{pre}package require {pkg}\n{body}'))
            P.append((f'{pkg}/{i}/proc',f'{pre}package require {pkg}\nproc p {{}} {{\n{body}}}\nputs [catch p m]; puts $m\n'))
            P.append((f'{pkg}/{i}/catch',f'{pre}package require {pkg}\nset total {val}\n{nm}puts [catch {{{c}}} m]$m\n{tail}\n'))
        P.append((f'{pkg}/{i}/param',f'{pre}package require {pkg}\nproc q {{which}} {{set total {val}\nset w(k) $which\n{c}\nputs $total\n}}\nputs [catch {{q total}} m]$m\n'))
        P.append((f'{pkg}/{i}/literal',f'{pre}package require {pkg}\nset total {val}\n{call%"total"}\nputs $total\n'))
else:
    V=('8.4','8.5','8.6','9.0','9.1')
    vals=['Inf','-Inf','NaN','inf','nan','Infinity','1e400','-1e400','1e308','1.5','1e-400']
    conds=['$b','($b)','!$b','!($b)','!!$b','-$b','+($b)','$b > 1','1 < $b','$b == $b','$b && 1','0 || $b','$b ? 1 : 0','$b + 0','$b eq "x"','abs($b)','double($b)','$b * 2']
    for v,c in itertools.product(vals,conds):
        P.append((f'{v} {c} if',f'proc p {{}} {{set b {v}; if {{{c}}} {{return yes}}; return no}}\nputs [catch p m]; puts $m\n'))
        P.append((f'{v} {c} expr',f'proc p {{}} {{set b {v}; return [expr {{{c}}}]}}\nputs [catch p m]; puts $m\n'))
        P.append((f'{v} {c} top',f'set b {v}\nputs [catch {{if {{{c}}} {{set r yes}} else {{set r no}}}} m]; puts $m\nputs [catch {{expr {{{c}}}}} m]; puts $m\n'))
def run(v,s):
    x=subprocess.run(['tclsh'+v],input=s,capture_output=True,text=True,timeout=30); return x.stdout,x.stderr.split('\n')[0]
def opt(b,v,ps,a):
    """Many files for one process; the marker after each program splits the output."""
    with tempfile.TemporaryDirectory() as d:
        fs=[]
        for i,s in enumerate(ps):
            f=f'{d}/{i:05}.tcl'; open(f,'w').write(s+f'#@@{i}\n'); fs.append(f)
        o=subprocess.run([b,'opt',*a,'--dialect','tcl'+v,*fs],capture_output=True,text=True); assert o.returncode==0,o.stderr[:300]
        out=[];rest=o.stdout
        for i in range(len(ps)):
            x,m,rest=rest.partition(f'#@@{i}\n'); assert m,(i,ps[i]); out.append(x+'\n')
        return out
S=[p[1] for p in P]; ex=T(4)
orig={v:list(ex.map(lambda s:run(v,s),S)) for v in V}
print(kind,len(P),'programs; originals that raise at the top level:',{v:sum(bool(x[1]) for x in orig[v]) for v in V})
for b in bins:
    for a in ([],['--profile','full']):
        n=w=0; bad=[]; text=0
        for v in V:
            R=opt(b,v,S,a)
            for (name,s),x,r,y in zip(P,orig[v],R,ex.map(lambda s:run(v,s),R)):
                n+=1
                if x!=y: bad.append((v,name,x,y))
        print(os.path.basename(b),' '.join(a) or 'default',f'{n-len(bad)}/{n} the same')
        def pairs(t): l=t.split('\n'); return list(zip(l[::2],l[1::2]))
        def worded(x,y):
            a,c=pairs(x[0]),pairs(y[0]); return kind=='doubles' and x[1]==y[1] and len(a)==len(c) and all(p==q or p[0]==q[0]=='1' for p,q in zip(a,c))
        k=len(bad); bad=[q for q in bad if not worded(q[2],q[3])]
        print('   an error before and after, other wording:',k-len(bad),'; a result or an error differs:',len(bad)); by={}
        for v,name,x,y in bad: by.setdefault(v,[]).append((name,x,y))
        for v,l in by.items():
            print('  ',v,len(l)); [print('     ',q) for q in l[:int(os.environ.get("SHOW","3"))]]
