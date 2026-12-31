# python3 sw.py NEW OLD TCLVER: `switch` and other hosts with built, written and computed bodies: original against optimised; output against OLD
import subprocess,os,sys,itertools,collections
from concurrent.futures import ThreadPoolExecutor
R=os.path.expanduser('~/src/tcl-lsp-steward/bin/tcl-');N,O,V=sys.argv[1:4];T='/tmp/steward-sets/bin/tclsh'+V
G=sys.argv[4] if len(sys.argv)>4 else 'abc';D='/tmp/steward-sw'+G.strip('-');os.makedirs(D,exist_ok=True)
A={'unset':'unset n','unl':'[list unset n]','incr':'incr n','incrl':'[list incr n]','set':'set n 7','setl':'[list set n 7]','put':'puts "in $n"','data':'$s','evd':'eval $s','up':'uplevel 0 $s','nop':'list 1','nopl':'[list list 1]','app':'append n x','linkl':'[list upvar 0 n q]','lind':'[list eval $s]','cc':'[concat unset n]'}
def w(b):return b if b[0] in '[$' and b!='$s' or b=='$s' else '{'+b+'}'
def inl(b):return b if b[0]=='[' or b=='$s' else '{'+b+'}'
H={'sw1':lambda b:f'switch $g abc a* {w(b)} default {{}}','sw2':lambda b:f'switch -glob -- $g a* {w(b)}','sw3':lambda b:f'switch -glob $g {{a* {{{b}}} default {{}}}}' if b[0] not in '[$' else None,'swl':lambda b:f'switch -glob -- $g [list a* {inl(b)} default {{}}]','swf':lambda b:f'switch -glob -- $g abd - a* {w(b)} default {{}}','swre':lambda b:f'switch -regexp -matchvar m -- $g {{^a}} {w(b)} default {{}}','swd':lambda b:f'switch $g zz {{}} default {w(b)}',
'csw':lambda b:f'catch {{switch -glob -- $g a* {w(b)}}}','cswl':lambda b:f'catch {{switch -glob -- $g [list a* {inl(b)}]}}','if':lambda b:f'if {{$g ne ""}} {w(b)}','ifsw':lambda b:f'if {{[string length [switch -glob -- $g [list a* {inl(b)}]]]}} {{list 2}}','cat':lambda b:f'catch {w(b)}','try':lambda b:f'try {w(b)} finally {{}}','fe':lambda b:f'foreach k 1 {w(b)}','time':lambda b:f'time {w(b)}','tryh':lambda b:f'try {{error a}} on error {{}} {w(b)}','ret':lambda b:f'set r [switch -glob -- $g a* {w(b)}]','ev':lambda b:f'eval {w(b)}','op':lambda b:f'switch $g abc a* {w(b)} abc {w(b)} default {{}}','op2':lambda b:f'switch $g -- abc {w(b)}','opl':lambda b:f'switch $g abc [list a* {inl(b)} abc {inl(b)}]','copl':lambda b:f'catch {{switch $g abc a* {w(b)} abc {w(b)}}}'}
if G!='abc':H={k:v for k,v in H.items() if k in('sw1','op','op2','opl','copl')}
S=['unset n','set n 9','incr n','list 1','append n z','error stop']
E={'pr':'puts [info exists n]; if {[info exists n]} {puts $n}','none':'','rd':'puts $n','un':'catch {unset n} m; puts $m','ow':'set n 1; puts $n'}
P={}
for (h,H_),(a,b),(e,E_),wh in itertools.product(H.items(),A.items(),E.items(),'pt'):
    c=H_(b)
    if c is None:continue
    body=f'set n 41\n{c}\n{E_}'
    drv='\n'.join(f'if {{[catch {{q {G} {{{s}}}}} m]}} {{puts E:$m}} else {{puts ok:$m}}' for s in S) if wh=='p' else ''
    if wh=='p':t='proc q {g s} {\n'+body+'\n}\n'+drv+'\n'
    else:t=''.join(f'set g {G}; set s {{{s}}}\n' for s in S[:1])+body+'\n'
    P[f'{h}.{a}.{e}.{wh}']=t
def sh(*c):
    p=subprocess.run(c,capture_output=True,text=True,timeout=60);return p.stdout,p.returncode
def one(k):
    f=f'{D}/{V}-{k}.tcl';open(f,'w').write(P[k]);o=sh(T,f);r=[]
    for prof in ('','full'):
        x=['--profile',prof] if prof else []
        g=[sh(R+b,'opt','--dialect','tcl'+V,*x,f)[0] for b in (N,O)]
        ok=[]
        for i,u in enumerate(g):
            if u==P[k]:ok.append(True);continue
            q=f+f'.{i}{prof}';open(q,'w').write(u);ok.append(sh(T,q)==o);os.remove(q)
        r.append((ok[0],ok[1],g[0]!=g[1]))
    return k,r
L=list(ThreadPoolExecutor(6).map(one,P))
print(V,len(P),'programs')
for i,p in enumerate(('default','full')):
    print(p,N,'wrong',sum(not r[i][0] for k,r in L),O,'wrong',sum(not r[i][1] for k,r in L),'output differs',sum(r[i][2] for k,r in L),[k for k,r in L if not r[i][0]][:8],[k for k,r in L if r[i][2]][:8])
