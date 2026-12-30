# p.py V new old...: `upvar`, `global`, `variable` and `namespace upvar` onto names that already exist (local, argument, array, element, link, traced, unset), in tclvm and
# the standalone runtime against tclsh. Every step runs in catch and prints its result, errorCode and the variables. SEED, N.
import sys,os,random,subprocess,collections
from concurrent.futures import ThreadPoolExecutor
V,*B=sys.argv[1:];v=float(V);os.makedirs('t',exist_ok=True);R=random.Random(int(os.environ.get('SEED','1')));c=R.choice
HEAD='''set g 1
array set ga {k 1 l 2}
set h 2
namespace eval ns {variable w 5; variable wa; array set wa {k 7}; variable u}
proc tr {args} {puts "trace [lindex $args 0] [lindex $args 1] [lindex $args end]"}
proc show {} {set i 0;foreach q {a b x arr g ga h w wa ::g ::h ::ns::w ::ns::u ::new} {set z z[incr i]; upvar 1 $q $z; if {[array exists $z]} {puts -nonewline "$q=([lsort [array get $z]]) "} elseif {[info exists $z]} {puts -nonewline "$q=[set $z] "}}; puts {}}
'''
def name():return c(['a','a','b','x','arr','arr(k)','g','ga','h','w','wa','new','a(k)','ga(k)','a::b','::g','::ns::w','q::a',''])
def target():return c(['g','h','ga','ga(k)','ga(zz)','new','nope(k)','a','arr','::g','::ns::w','ns::w','::ns::wa','ns::wa(k)','::ns::u','::no::x',''])
def lvl():return c(['0','0','1','1','#0','#0','','#1','2','#9','-1','1a','x'])
def cmd():
    r=R.random();l=lvl()
    if r<.5:return f'upvar {l} '+' '.join(f'{target() or "{}"} {name() or "{}"}' for _ in range(c([1,1,1,2])))+c(['']*9+[' odd'])
    if r<.65:return 'global '+' '.join((name() or '{}') for _ in range(c([1,1,2])))
    if r<.8:return 'variable '+c([f'{name() or "{}"}',f'{name() or "{}"} 7',f'{name() or "{}"} 7 {name() or "{}"}'])
    if r<.9 and v>=8.5:return f'namespace upvar {c(["::ns","ns","::","nope"])} {c(["w","wa","u","wa(k)","g","zz"])} {name() or "{}"}'
    return c(['unset a','unset b','unset arr','unset arr(k)','unset -nocomplain x','unset g','unset ::g','unset ::ns::w'])
def use():return c(['set a 9','incr b','append x z','set arr(k) 3','set g 8','set ::g 4','set ::ns::w 6','lappend h q','set ga(k) 5','set wa(k) 8','info exists a','info exists g','array names arr','info locals','info vars a','set w','unset x','set a(k) 2','array set x {p 1}','info globals new','trace variable a w tr' if v<9 else 'trace add variable a write tr','rename_none'])
def setup():
    S=[c(['set a 1','set a 1','array set a {k 1}','upvar #0 g a','global a','']),c(['set b 2','upvar 0 a b','']),c(['','array set arr {k 1}','set arr 1']),c(['','trace %s a %s tr'%(('variable','w') if v<9 else ('add variable','write')),'trace %s a %s tr'%(('variable','u') if v<9 else ('add variable','unset'))]),c(['','unset a','set x 1; unset x','info exists x'])]
    return [s for s in S if s]
P={}
for i in range(int(os.environ.get('N','1000'))):
    S=[f'catch {{{s}}}' for s in setup()]
    for j in range(R.randint(2,5)):
        z=cmd() if R.random()<.65 or j==0 else use();S+=[f'set ::errorCode NONE; puts "{j} [catch {{{z}}} ::m] $::m <$::errorCode>"','show'] if z!='rename_none' else []
    b='\n    '.join(S);r=R.random()
    if r<.6:t=f'proc p {{a args}} {{\n    {b}\n}}\nproc q {{}} {{set a out; array set arr {{o 1}}; p 5; show}}\nq\nshow\n'
    elif r<.7:t=b.replace('\n    ','\n')+'\n'
    elif r<.8:t=f'namespace eval ns {{\n    {b.replace("show","::show").replace(" tr}"," ::tr}")}\n}}\nshow\n'
    elif r<.9:t=f'namespace eval ns {{proc p {{a}} {{\n    {b.replace("show","::show").replace(" tr}"," ::tr}")}\n}}}}\nns::p 5\nshow\n'
    elif v>=8.5:t=f'apply {{{{a}} {{\n    {b}\n}}}} 5\nshow\n'
    else:t=b.replace('\n    ','\n')+'\n'
    P[f'{i:05}']=HEAD+t
for k in P:open(f't/{V}.{k}.tcl','w').write(P[k])
def run(a):
    n,k=a;f=f't/{V}.{k}.tcl';C={'tc':['tclsh'+V,f]}.get(n) or (['../../bin/tclvm-'+n[3:],'--tcl-version',V,f] if n[:2]=='vm' else ['../../bin/run_script-'+n[3:],'--quiet','--tcl-version',V,f])
    try:r=subprocess.run(C,capture_output=True,timeout=20,stdin=subprocess.DEVNULL);return n,k,r.stdout.decode('utf8','replace')+('' if r.returncode==0 else f'[exit {"crash" if r.returncode<0 or r.returncode>100 else 1}]')
    except subprocess.TimeoutExpired:return n,k,'T'
E=['tc']+[f'{t}-{b}' for t in('vm','rs') for b in B]
with ThreadPoolExecutor(5) as e:
    O=collections.defaultdict(dict)
    for n,k,o in e.map(run,[(n,k) for k in P for n in E]):O[n][k]=o
bad={n:{k for k in P if O[n][k]!=O['tc'][k]} for n in E[1:]};print(V,len(P),'programs, stopped in tclsh',sum('[exit' in x for x in O['tc'].values()))
def first(n,k):
    x,y=O['tc'][k].split('\n'),O[n][k].split('\n')
    for i,(p,q) in enumerate(zip(x+['<end>'],y+['<end>'])):
        if p!=q:return p[:150],q[:150]
    return '',''
for t in('vm','rs'):
    n=f'{t}-{B[0]}'
    for b in B:print(t,b,'wrong',len(bad[f'{t}-{b}']),'crash',sum('crash' in O[f'{t}-{b}'][k] for k in P))
    for o in B[1:]:l=sorted(bad[n]-bad[f'{t}-{o}']);print('  WORSE than',o,len(l),l[:15],'better',len(bad[f'{t}-{o}']-bad[n]));[print('   ',k,'want',first(n,k)[0],'\n          got ',first(n,k)[1]) for k in l[:8]]
    G=collections.defaultdict(list)
    for k in sorted(bad[n]):a,b_=first(n,k);G[' '.join(a.split()[2:9])+' | '+' '.join(b_.split()[2:9])].append(k)
    for g,l in sorted(G.items(),key=lambda x:-len(x[1]))[:int(os.environ.get('SHOW','12'))]:print('    ',len(l),l[0],g)
