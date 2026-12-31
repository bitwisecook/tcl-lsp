"""Programs for the second repair of #3737: computed names in brackets, procedures replaced, objects made again under one name, bodies that run a caller's script (other file).
SEED=1 N=100 J=2 python3 gen2.py SERVER 8.6|9.0,9.1    BREAK must be 0
SEED=1 N=100 python3 gen2.py warn 8.6 NEW [OLD]         FALSE and LOST must be 0"""
import random,os,sys,re,subprocess,collections,pathlib
import renlib as L
R=random.Random(int(os.environ.get('SEED','1')));N=int(os.environ.get('N','100'));NINE=os.environ.get('NINE')
L.NEW[0]=lambda f,w:[('free','Zfresh' if w[0].isupper() else 'zfresh')]
C=lambda:R.choice(['A','B','D'])
def new():return R.choice(['%s new','%s new','%s create ::u[incr ::cnt]'])%C()
CLS="""oo::class create A {
  method ping {} {return Ap}
  method onlya {} {return Aa}
}
oo::class create B {
  method ping {} {return Bp}
  method onlyb {} {return Bb}
}
oo::class create D {%s
  method ping {} {return Dp}
  method onlyd {} {return Dd}
}
set cnt 0; set nm r; set k0 0
proc nameof {} {return r}
proc setin {n v} {uplevel 1 [list set $n $v]; return 1}
proc setup {n v} {upvar 1 $n x; set x $v; return 1}
proc quiet {args} {return 0}
"""
def chg():
    """a write that the body does not show: the name is computed, in a bracket"""
    o=new();return R.choice(['set z [string length [set $n [%s]]]','set z [set $n [%s]]','quiet [set $n [%s]]','if {[string length [set $n [%s]]]} {set z 1}','set z [set [nameof] [%s]]','set z [set [set n] [%s]]','quiet [setin $n [%s]]','quiet [setin r [%s]]','quiet [setup r [%s]]','setup $n [%s]','set z [lassign [list [%s]] $n]','lassign [list [%s]] r','foreach $n [list [%s]] {}','set z [catch {set $n [%s]}]','quiet [eval [list set $n [%s]]]','expr {[string length [set $n [%s]]] > 0}','set z "[set $n [%s]]"','quiet [lindex [list [set $n [%s]]] 0]','upvar 0 r q; set q [%s]','upvar 0 $n q; set z [set q [%s]]','dict set h x [set $n [%s]]','while {[string length [set $n [%s]]] && $c} {set c 0}','set z 1; quiet [set zz [%s]]','quiet [%s]'])%o
def fac(i,scr):
    """one factory; scr: it runs a script that the caller gives"""
    a=[]
    if scr:
        a='c s'
        b=R.choice(['  eval $s\n  %s','  eval $s\n  return [%s]','  set r [%s]\n  eval $s\n  return $r','  if {$c} $s\n  %s','  foreach q {1} $s\n  return [%s]','  catch $s\n  %s','  set r [%s]\n  catch $s\n  return $r','  set z [eval $s]\n  %s','  set r [%s]\n  time $s\n  return $r','  if {$c} {eval $s}\n  set r [%s]\n  return $r','  set r [%s]\n  if 1 $s\n  set r','  uplevel 1 $s\n  %s','  set r [%s]\n  uplevel 1 $s\n  return $r','  try $s finally {set z 1}\n  %s','  set r [%s]\n  namespace eval :: $s\n  return $r'])%new()
    else:
        a='c';k=chg();k=R.choice(['  if {$c} {%s}'%k,'  '+k,'  '+k]);n=R.choice(['  set n r\n','  set n $::nm\n','  set n r\n','  set n [nameof]\n'])
        x=R.random()
        if x<.6:b=n+'  set r [%s]\n%s\n  %s'%(new(),k,R.choice(['return $r','set r','return [set r]','return $r']))
        elif x<.8:b=R.choice(['  return [[lindex {A B D} $c] new]','  return [%s]'%new(),'  if {$c} {return [%s]}\n  %s'%(new(),new()),'  set k [lindex {A B} $c]\n  return [$k new]','  %s'%new(),'  time {set z 4}\n  return [%s]'%new(),'  eval {set z 4}\n  %s'%new(),'  apply {{} {set z 4}}\n  return [%s]'%new(),'  namespace eval :: {set zz 4}\n  %s'%new()])
        else:
            m=R.choice(['  ::ob%d destroy\n','  rename ::ob%d {}\n'])%i;p,q=C(),C()
            b=f'  catch {{::ob{i} destroy}}\n  set r [{p} create ::ob{i}]\n'+R.choice(['  if {$c} {\n  %s  %s create ::ob%d\n  }\n'%(m,q,i),'  '+m+'  %s create ::ob%d\n'%(q,i),'  set p $r\n  $p destroy\n  %s create $p\n'%q,'  set p $r\n  if {$c} {$p destroy; %s create $p}\n'%q,'  oo::objdefine $r class %s\n'%q,'  set p $r\n  oo::objdefine $p class %s\n'%q,'  foreach p [list $r] {$p destroy; %s create $p}\n'%q,'  quiet [$r destroy] [%s create $r]\n'%q,''])+'  return $r'
    t=R.random()
    if t<.6:return f'proc mk{i} {{{a}}} {{\n{b}\n}}\n',f'mk{i}'
    b=b.replace('\n','\n  ')
    if t<.85:return f'oo::class create F{i} {{\n  method mk{i} {{{a}}} {{\n  {b}\n  }}\n}}\nset fac{i} [F{i} new]\n',f'$::fac{i} mk{i}'
    return f'oo::class create H{i} {{\n  self method mk{i} {{{a}}} {{\n  {b}\n  }}\n}}\n',f'H{i} mk{i}'
def script():
    o=new().replace('::u[incr ::cnt]','::v[incr ::cnt]');return R.choice(['{return [%s]}','{return [%s]}','{set r [%s]}','{set r [%s]}','{set z 1}','{}','{if {$c} {return [%s]}}','{setin r [%s]}','[list set r [%s]]','[list return [%s]]','{return -code return [%s]}','{quiet [%s]}','$::scr']).replace('%s',o)
def replace_(names):
    f=R.choice(names) if names else 'mk9';o=new()
    return R.choice([f'proc {f} {{c}} {{{o}}}\n',f'rename {f} old_{f}\nproc {f} {{c}} {{{o}}}\n',f'rename {f} {{}}\nproc oth {{c}} {{{o}}}\ninterp alias {{}} {f} {{}} oth\n',f'proc oth {{c}} {{{o}}}\nrename {f} {{}}\nrename oth {f}\n',f'proc oth {{c}} {{{o}}}\nset q {f}\nrename $q {{}}\nrename oth $q\n',f'proc oth {{c}} {{{o}}}\nproc swap {{a b}} {{rename $b {{}}; rename $a $b}}\nswap oth {f}\n',f'proc oth {{c}} {{{o}}}\nrename {f} {{}}\ninterp alias {{}} {f} {{}} oth\n',f'set q {f}\nproc $q {{c}} {{{o}}}\n',f'rename {f} old_{f}\nproc {f} {{c}} {{old_{f} $c}}\n',f'proc oth {{c}} {{{o}}}\nforeach q {{{f}}} {{interp alias {{}} $q {{}} oth}}\n',f'namespace eval nx {{proc {f} {{c}} {{{o}}}; namespace export {f}}}\nnamespace import -force ::nx::{f}\n'])
def again(o):
    """after `set o [...]`: the object is replaced by another under its name"""
    q=C();return R.choice(['$o destroy; %s create $o','set p $o; $p destroy; %s create $p','set p $o; $o destroy; %s create $p','rename $o {}; %s create $o','oo::objdefine $o class %s','set p $o; oo::objdefine $p class %s','if {$c} {$o destroy; %s create $o}','remake $o %s','foreach p [list $o] {$p destroy; %s create $p}','set h(k) $o; $h(k) destroy; %s create $h(k)']).replace('$o','$'+o)%q
def prog():
    cls=CLS%R.choice(['','\n  superclass A','\n  superclass B'])+'proc remake {p k} {$p destroy; $k create $p}\nset scr {set r [B new]}\n';f='';F=[]
    for i in range(R.randint(1,3)):
        s=R.random()<.4;t,n=fac(i,s);f+=t;F.append((n,s))
    pr=[n for n,s in F if n.startswith('mk') and not s];mid=''
    if pr and R.random()<.45:mid=replace_(pr);w=R.random();mid=mid if w<.6 else 'if {$k0} {\n%s}\n'%mid if w<.75 else 'proc doit {} {\n%s}\ndoit\n'%mid.replace('set q','upvar #0 zq q; set q')
    main='';ids=0
    for _ in range(R.randint(3,6)):
        n,s=R.choice(F);a=R.choice(['$c','0','1','$c'])
        call=f'{n} {a} {script()}' if s else f'{n} {a}'
        x=R.random();o='o' if os.environ.get('SAME') else 'o%d'%ids
        if x<.3:
            m=R.choice(['ping','onlya','onlyb','onlyd','nosuch']);ids+=1;main+=f'  if {{[catch {{[{call}] {m}}} e]}} {{puts "U{ids} bad"}} else {{puts "U{ids} $e"}}\n';continue
        main+=f'  catch {{set {o} [{call}]}}\n' if x<.45 else f'  set {o} [{call}]\n'
        if R.random()<.35:main+='  catch {%s}\n'%again(o) if R.random()<.3 else '  %s\n'%again(o)
        for m in R.sample(['ping','onlya','onlyb','onlyd','nosuch'],R.randint(1,3)):ids+=1;main+=f'  if {{[catch {{${o} {m}}} e]}} {{puts "U{ids} bad"}} else {{puts "U{ids} $e"}}\n'
    main='foreach c {0 1} {\n'+main+'}\n' if R.random()<.7 else 'proc go {c} {\n'+main+'}\ngo 0; go 1\n'
    S=lambda f:f'source [file join [file dirname [info script]] {f}]\n';z=R.random()
    if z<.25:return cls+f+mid+main
    if z<.4:return '--- lib.tcl\n'+cls+'--- main.tcl\n'+S('lib.tcl')+f+mid+main
    if z<.65:return '--- lib.tcl\n'+cls+f+'--- main.tcl\n'+S('lib.tcl')+mid+main
    if z<.8:return '--- lib.tcl\n'+cls+f+mid+'--- main.tcl\n'+S('lib.tcl')+main
    if z<.9 and mid:return '--- lib.tcl\n'+cls+f+'--- late.tcl\n'+mid+'--- main.tcl\n'+S('lib.tcl')+S('late.tcl')+main
    return '--- lib.tcl\n'+cls+'--- fac.tcl\n'+f+'--- main.tcl\n'+S('lib.tcl')+S('fac.tcl')+mid+main
for i in range(N):L.add(f'v.{i:04}',prog(),'ping onlya onlyb onlyd mk0 mk1 mk2 A B')
if __name__=='__main__' and sys.argv[1]!='warn':L.main()
elif __name__=='__main__':
    V=sys.argv[2];B=sys.argv[3:];D=pathlib.Path('/tmp/r/wways2/%d'%os.getpid());c=collections.Counter();ex=collections.defaultdict(list);W=collections.defaultdict(dict);T={}
    for n,(files,_,_) in L.P.items():
        d=D/n;d.mkdir(parents=True,exist_ok=True);[p.unlink() for p in d.iterdir()]
        for f,t in files.items():(d/f).write_text(t)
        r=L.run(files,V)
        if r[0]:c['base fails']+=1;continue
        T[n]={u:any(not x.endswith(' bad') for x in r[1].split('\n') if x.startswith(u+' ')) for u in set(re.findall(r'(?m)^(U\d+) ',r[1]))}
    from concurrent.futures import ThreadPoolExecutor
    dg=lambda a:subprocess.run([os.environ.get('BIN','/home/user/bin')+'/tcl-'+a[0],'diag','--dialect','tcl'+V,str(D/a[1]/a[2])],capture_output=True,text=True).stdout
    jobs=[(b,n,f) for b in B for n in T for f in L.P[n][0]]
    with ThreadPoolExecutor(int(os.environ.get('J','3'))) as e:OUT=dict(zip(jobs,e.map(dg,jobs)))
    for b in B:
        for n in T:
            for f,t in L.P[n][0].items():
                o=OUT[b,n,f];ls=t.split('\n')
                for m in re.finditer(r'(?m)^\S+?:(\d+):(\d+): \w+ +(W308) +(.*)$',o):
                    u=re.search(r'"(U\d+) bad',ls[int(m[1])-1]);W[b][n,f,m[1],m[2]]=('outside' if not u else 'not run' if u[1] not in T[n] else 'false' if T[n][u[1]] and 'typeof' not in ls[int(m[1])-1] else 'guarded' if T[n][u[1]] else 'true',m[4])
    print(V,len(T),'programs',dict(c),'calls',sum(map(len,T.values())),'that never work',sum(not x for t in T.values() for x in t.values()))
    for b in B:print(b,'W308',dict(collections.Counter(k for k,_ in W[b].values())))
    for q,(k,t) in list(W[B[0]].items()):
        if k in('false','guarded','outside'):print('  ',k.upper(),*q,t)
    for o in B[1:]:
        l=[q for q in W[o] if W[o][q][0]=='true' and q not in W[B[0]]];print('LOST against',o,len(l),'| NEW true',sum(W[B[0]][q][0]=='true' and q not in W[o] for q in W[B[0]]))
        for q in l[:40]:print('   LOST',*q,W[o][q][1])
