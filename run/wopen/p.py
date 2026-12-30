# (STEP=4 runs every fourth program, the default for all versions but 8.6)
# wopen: scripts that Tcl can't parse to the end, given to each command that takes a body, in several ways: python3 p.py VERSION NEW [OLD]
import sys,os,re,subprocess,collections
from concurrent.futures import ThreadPoolExecutor
V,*B=sys.argv[1:];v=float(V);J=int(os.environ.get('J','3'));D=f'/tmp/r/wopen/{V}'+os.environ.get('TAG','');os.makedirs(D,exist_ok=True)
OPEN={'quote':r'append ::log \"b','bracket':r'append ::log \[b','brace':r'append ::log \{b','close':r'append ::log b\}','extra':r'append ::log {b}c','qextra':r'append ::log \"b\"c','var':r'append ::log \$z(b','varb':r'append ::log \${z','close2':r'\} append ::log b','close3':r'append ::log \]','fine':'append ::log b','inner':r'if 1 \{append ::log \"b\}','innerb':r'if 1 \{append ::log \[b\}','cmdsub':r'set q \[append ::log c\; append ::log \"d\]','comment':r'# \"b','slash':'append ::log b\\\\\\\\'}
TAIL={'last':'%s','mid':'%s\\nappend ::log e','semi':'%s; append ::log e'}
CMD={'if':'if 1 $x','ifthen':'if 1 then $x','else':'if 0 {} else $x','elseif':'if 0 {} elseif 1 $x','ifno':'if 0 $x','while':'while {[incr i] < 3} $x','whileno':'while 0 $x','for':'for {set i 0} {$i < 2} {incr i} $x','forstart':'for $x {$i < 2} {incr i} {}','fornext':'for {set i 0} {$i < 2} $x {incr i}','foreach':'foreach i {1 2} $x','foreachno':'foreach i {} $x','catch':'catch $x r','eval':'eval $x','uplevel':'uplevel 0 $x','uplevelg':'uplevel #0 $x','time':'time $x 2','nseval':'namespace eval n $x','switch':'switch a a $x','switchl':'switch a [list a $x]','switchd':'switch b [list a {} default $x]','after':'after 1 $x; after 40 {set done 1}; proc bgerror m {append ::log <$m>}; vwait done','trace':'set t 1; trace add variable t write "$x;#"; set t 2'}
if v>=8.5:CMD.update({'dictfor':'dict for {k w} {a 1} $x','dictupd':'set d {a 1}; dict update d a q $x','dictwith':'set d {a 1}; dict with d $x','apply':'apply [list {} $x]'})
if v>=8.6:CMD.update({'try':'try $x','tryon':'try {error e} on error {} $x','tryfin':'try {} finally $x','lmap':'lmap i {1 2} $x','coro':'coroutine co eval $x'})
CMD['proc']='proc p {} $x; p'
def way(k,c):
    yield 'plain',c
    if k in('after','trace','proc') or ';' in c.split('$x')[0]:return
    if '[list' in c:return
    w=c.replace('{[incr i] < 3}','"\\[incr i] < 3"').replace('{$i < 2}','"\\$i < 2"')
    yield 'list','eval [list '+w+']'
    yield 'upl','uplevel 0 [list '+w+']'
    yield 'str','eval "'+c.replace('"','\\"').replace('$i','\\$i').replace('[incr','\\[incr').replace('$x','{$x}')+'"'
    if v>=8.5:yield 'exp','set l [list '+w+']; {*}$l'
    yield 'cmdl','proc g {x} {set i 0; eval [list '+w+']}; g $x'
    yield 'inproc','proc g {x} {set i 0; '+c+'}; g $x'
P={}
for o,s in OPEN.items():
    for t,f in TAIL.items():
        for k,c in CMD.items():
            for n,w in way(k,c):
                P['.'.join((k,n,o,t))]='set log {}; set i 0; set z(b) 1\nset x "append ::log a; %s"\nputs [catch {%s} m]:$m:$log\n'%(f%s,w)
def out(c):
    try:r=subprocess.run(c,capture_output=True,timeout=60)
    except subprocess.TimeoutExpired:return 'TIMEOUT'
    return r.stdout.decode('utf8','replace') if r.returncode==0 else 'RC%d %s'%(r.returncode,(r.stdout+r.stderr)[-150:])
# 60 programs in one process, each in its own child interpreter with its own output
K=sorted(k for k in P if re.search(os.environ.get('ONLY','.'),k))[int(os.environ.get('OFF','0'))::int(os.environ.get('STEP','1' if V=='8.6' else '4'))];CH=[K[i:i+40] for i in range(0,len(K),40)]
def tclq(s):return ''.join(c if c.isalnum() else '\\n' if c=='\n' else '\\'+c for c in s)
for i,ch in enumerate(CH):
    with open(f'{D}/{i}.tcl','w') as f:
        for k in ch:f.write(f'interp create i; puts "@@ {k}"; if {{[catch {{i eval {tclq(P[k])}}} m]}} {{puts "ERR $m"}}; interp delete i\n')
def split(t):
    r={}
    for b in t.split('@@ ')[1:]:k,_,x=b.partition('\n');r[k]=re.sub(r'[\d.]+(?= microseconds)','N',x)
    return r
def run(a):
    n,i=a;f=f'{D}/{i}.tcl'
    return a,split(out({'tclsh':['tclsh'+V,f],'vm':['/home/user/bin/tclvm-'+n[3:],'--tcl-version',V,f],'rs':['/home/user/bin/run_script-'+n[3:],'--tcl-version',V,'--quiet',f]}[n[:2] if n!='tclsh' else n]))
if __name__=='__main__':
    E=['tclsh']+[e+'-'+b for b in B for e in('vm','rs')];R=collections.defaultdict(dict)
    with ThreadPoolExecutor(J) as e:
        for (n,i),d in e.map(run,[(n,i) for n in E for i in range(len(CH))]):R[n].update(d)
    print(V,'programs',len(K),'raise in tclsh',sum(x.startswith('1:') for x in R['tclsh'].values()),'no answer in tclsh',len(K)-len(R['tclsh']))
    bad={n:{k for k in K if R[n].get(k)!=R['tclsh'].get(k)} for n in E[1:]}
    for n in E[1:]:
        res={k for k in bad[n] if (R[n].get(k) or '?').split(':')[0]!=R['tclsh'].get(k,'?').split(':')[0] or (R[n].get(k) or '?').rsplit(':',1)[-1]!=R['tclsh'].get(k,'?').rsplit(':',1)[-1]}
        print(n,'wrong',len(bad[n]),'of these another result, not only another text',len(res))
    if len(B)>1:
        for e in('vm','rs'):
            w=bad[f'{e}-{B[0]}']-bad[f'{e}-{B[1]}'];print(e,'WORSE',len(w),'better',len(bad[f'{e}-{B[1]}']-bad[f'{e}-{B[0]}']))
            for k in sorted(w)[:12]:print('  ',k,repr(R['tclsh'].get(k)),repr(R[f'{e}-{B[0]}'].get(k)),repr(R[f'{e}-{B[1]}'].get(k)))
    for e in('vm','rs'):
        n=f'{e}-{B[0]}';c=collections.Counter((k.split('.')[2],R['tclsh'].get(k),R[n].get(k)) for k in bad[n])
        for q,m in c.most_common(12):print(n,m,[k for k in sorted(bad[n]) if (k.split('.')[2],R['tclsh'].get(k),R[n].get(k))==q][0],*map(repr,q[1:]))
