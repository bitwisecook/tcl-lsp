"""wways: random programs whose procedures, methods and class methods return objects of different classes on different ways out (#3737)
SEED=1 N=150 J=4 python3 gen.py SERVER 8.6|9.0,9.1    renames every name at every place; BREAK must be 0
SEED=1 N=150 python3 gen.py warn 8.6 NEW [OLD]        W308 with truth from tclsh: FALSE must be 0 (the call works for some c), LOST = true ones of OLD that NEW lacks
A third of the programs have two files."""
import random,os,sys,re,subprocess,collections,pathlib
import renlib as L
R=random.Random(int(os.environ.get('SEED','1')));N=int(os.environ.get('N','150'));NINE=os.environ.get('NINE')
L.NEW[0]=lambda f,w:[('free','Zfresh' if w[0].isupper() else 'zfresh')]
CL=['A','B','D']
def cond():return R.choice(['$c','!$c','$c == 1','$c > 0 && 1','[string equal $c 1]','$c eq "1"','[incr ::cnt] > 0 && $c'])
def obj(fs,meth,own):
    x=R.random();k=R.choice(CL)
    if x<.5:return k+' new'
    if x<.6:return k+' create ::ob[incr ::cnt]'
    if fs and x<.85:return R.choice(fs)%'$c' if '%s' in fs[0] else k+' new'
    if own and x<.92:return R.choice(own)
    if meth and x<.97:return 'self'
    return k+' new'
def leaf(e,last):
    o=obj(*e);q=R.random()
    if last and q<.35:return o
    if q<.7:return 'return [%s]'%o
    if q<.8:return 'set v%d [%s]\nreturn $v%d'%((i:=R.randint(1,2)),o,i)
    if last and q<.88:return 'set v%d [%s]'%(R.randint(1,2),o)
    if q<.92:return 'return -level 0 [%s]'%o if last else 'return [%s]'%o
    if last and q<.96 :return R.choice(['eval {%s}','eval [list %s]','if 1 {%s}','set v1 [list [%s]]\nlindex $v1 0'])%o
    return 'set r [%s]\nset r2 $r\nreturn $r2'%o
EV=os.environ.get('EV')
def early(e):
    """EV=1: a command that runs a script before the way out; half of the scripts can't leave the body"""
    s=obj(*e);c=cond()
    if R.random()<.5:return R.choice(['eval $::cfg\n','eval {set z 3}\n','time {set z 3}\n','time $::cfg\n','apply {{} {set z 3}}\n','apply {{} {return 3}}\n','namespace eval :: {set zz 3}\n','namespace eval :: $::cfg\n','uplevel 1 {set zz 3}\n','uplevel #0 {set zz 3}\n','eval [list set z $c]\n','catch {set z 3}\n','catch $::cfg\n','foreach q {1 2} $::cfg\n','if 1 $::cfg\n','subst {[set z 4]}\n','lsort -command {string compare} {b a}\n','after 0 {set zz 1}\n','eval {eval {set z 4}}\n'])
    q=s.replace('$c','1')
    o=[f'eval {{if {{{c}}} {{return [{s}]}}}}\n',f'time {{if {{{c}}} {{return [{s}]}}}}\n',f'if {{{c}}} {{eval {{return [{s}]}}}}\n',f'if {{{c}}} {{eval return [list [{s}]]}}\n',f'set s {{return [{s}]}}\nif {{{c}}} $s\n',f'set s {{return [{s}]}}\nif {{{c}}} {{eval $s}}\n',f'set s {{return [{s}]}}\nif {{{c}}} {{time $s}}\n',f'if {{{c}}} {{foreach q {{1}} {{eval {{return [{s}]}}}}}}\n']
    if s!='self' and 'my ' not in s:o+=[f'set s {{return [{q}]}}\nif {{{c}}} {{uplevel 1 $s}}\n',f'if {{{c}}} {{uplevel 1 {{return [{q}]}}}}\n',f'if {{{c}}} {{namespace eval :: {{return -code return [{q}]}}}}\n']
    return R.choice(o)
ind=lambda s:'\n'.join('  '+l for l in s.split('\n'))
def body(e,d=2,last=True):
    """statements, each way out gives an object; last: its value is the value of the whole"""
    pre=early(e) if EV and R.random()<.6 else ''
    for _ in range(R.choice([0,0,1,1,2])):
        s=ind(body(e,0,False));pre+=R.choice([f'if {{{cond()}}} {{\n{s}\n}}\n',f'if {{{cond()}}} {{\n{s}\n}}\n',f'foreach q {{1 2}} {{\nif {{{cond()}}} {{\n{s}\n}}\n}}\n',f'switch -- $c {{\n1 {{\n{s}\n}}\ndefault {{set z 1}}\n}}\n',f'try {{\nif {{{cond()}}} {{\n{s}\n}}\n}} finally {{set z 2}}\n','set z [string length $c]\n',f'catch {{set z [expr {{$c + 1}}]}}\n',f'while {{{cond()}}} {{\n{s}\n}}\n',f'if {{{cond()}}} {{error no}}\n' if R.random()<.15 else ''])
    if d and R.random()<.5:
        a,b=ind(body(e,d-1,last)),ind(body(e,d-1,last))
        return pre+R.choice([f'if {{{cond()}}} {{\n{a}\n}} else {{\n{b}\n}}',f'if {{{cond()}}} {{\n{a}\n}} else {{\n{b}\n}}',f'if {{{cond()}}} {{\n{a}\n}} elseif {{$c < 5}} {{\n{b}\n}} else {{A new}}',f'switch $c {{\n1 {{\n{a}\n}}\n0 - 2 {{\n{b}\n}}\ndefault {{\nreturn [B new]\n}}\n}}',f'try {{\nif {{{cond()}}} {{error e}}\n{a}\n}} on error {{}} {{\n{b}\n}}'])
    return pre+leaf(e,last)
def prog():
    meths={'A':['ping','onlya'],'B':['ping','onlyb'],'D':['onlyd','ping','onlya'] if R.random()<.5 else ['onlyd']}
    sup={'D':R.choice(['','','A','B'])};own=[];o=['set cnt 0'+(R.choice(['; set cfg {set z 5}','; set cfg {}']) if EV else '')];late=''
    for k in CL:
        b=[f'method {m} {{}} {{return {k}{m}}}' for m in meths[k]]
        if sup.get(k):b.insert(0,'superclass '+sup[k])
        if k!='B' and R.random()<.3:
            x=R.choice(['B new','B create ::sp[incr ::cnt]']);f=R.choice(['self method new {} {%s}','self method new args {return [%s]}','self forward new B new','self {method new {} {%s}}','self method create n {%s}'])
            b.append(f%x if '%s' in f else f)
            if R.random()<.6:b.append(f'self method spawn {{}} {{return [my {"create ::sq[incr ::cnt]" if "create n" in f else "new"}]}}');own.append(k+' spawn')
        if R.random()<.12 and 'self' not in ' '.join(b):late+=R.choice([f'oo::objdefine {k} method new {{}} {{B new}}\n' if k!='B' else '',f'oo::define {k} method late {{}} {{return l}}\n'])
        o.append((k,f'oo::class create {k} {{\n'+ind('\n'.join(b))+'\n}'))
    order=CL if sup['D'] else R.sample(CL,3);d=dict(x for x in o if isinstance(x,tuple));cls=o[0]+'\n'+'\n'.join(d[k] for k in order)+'\n'+late
    fs=[];fac='';uses=[]
    for i in range(R.randint(1,3)):
        nm=f'mk{i}';t=R.random()
        if t<.45:fac+=f'proc {nm} {{c}} {{\n{ind(body((list(fs),False,own)))}\n}}\n';fs.append(nm+' %s')
        elif t<.9:
            sub=R.random()<.3
            fac+=f'oo::class create F{i} {{\n  method {nm} {{c}} {{\n{ind(ind(body((list(fs)+([f"my {nm}b %s"] if R.random()<.3 else []),True,own))))}\n  }}\n  method {nm}b {{c}} {{{R.choice(CL)} new}}\n  method ping {{}} {{return F}}\n}}\n'
            if sub:fac+=f'oo::class create G{i} {{\n  superclass F{i}\n  method {nm} {{c}} {{\n    if {{{cond()}}} {{return [next $c]}}\n    {R.choice(CL)} new\n  }}\n}}\n'
            fac+=f'set fac{i} [{R.choice("GF") if sub else "F"}{i} new]\n';fs.append(f'$::fac{i} {nm} %s')
        else:fac+=f'oo::class create H{i} {{\n  self method {nm} {{c}} {{\n{ind(ind(body((list(fs),False,own))))}\n  }}\n}}\n';fs.append(f'H{i} {nm} %s')
    fac+='proc use {x} {$x ping}\n';ids=0;main=''
    src=fs*2+own*2
    for _ in range(R.randint(3,6)):
        f=R.choice(src);f=f%R.choice(['$c','0','1','$c']) if '%s' in f else f;m=R.choice(['ping','ping','onlya','onlyb','onlyd','nosuch'])
        for call in R.choice([[f'[{f}] {m}'],[f'set o [{f}]; $o {m}'],['O'],[f'set o [{f}]; use $o'],['N']]):
            if call=='O':
                main+=f'  set o [{f}]\n'
                for m in R.sample(['ping','onlya','onlyb','onlyd','nosuch'],3):ids+=1;main+=f'  if {{[catch {{$o {m}}} e]}} {{puts "U{ids} bad"}} else {{puts "U{ids} $e"}}\n'
                continue
            if call=='N':call=f'set o [{f}]; if {{[info object isa typeof $o A]}} {{$o onlya}} elseif {{[info object isa typeof $o B]}} {{$o onlyb}} else {{$o onlyd}}'
            ids+=1;main+=f'  if {{[catch {{{call}}} e]}} {{puts "U{ids} bad"}} else {{puts "U{ids} $e"}}\n'
    main='foreach c {0 1} {\n'+main+'}\n';z=R.random();s='source [file join [file dirname [info script]] lib.tcl]\n'
    if z<.17:return '--- lib.tcl\n'+cls+'--- main.tcl\n'+s+fac+main
    if z<.34:return '--- lib.tcl\n'+cls+fac+'--- main.tcl\n'+s+main
    return cls+fac+main
for i in range(N):L.add(f'w.{i:04}',prog(),'ping onlya onlyb onlyd mk0 mk1 A B new spawn')
if __name__=='__main__' and sys.argv[1]!='warn':L.main()
elif __name__=='__main__':
    V=sys.argv[2];B=sys.argv[3:];D=pathlib.Path('/tmp/r/wways/%d'%os.getpid());c=collections.Counter();ex=collections.defaultdict(list);W=collections.defaultdict(dict);T={}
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
