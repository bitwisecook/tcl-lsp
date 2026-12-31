# rep.py NEW OLD: steward replay of the issues of #3748 on `rust` 00349056b5; each case: right on NEW? right on OLD?
import subprocess,sys,os,re,tempfile
B='/tmp/steward-sets/bin/';sys.path[:0]=['/tmp/steward-sets/run/wlsp'];import lsp
D=tempfile.mkdtemp(prefix='steward-rep9');n=0;env={**os.environ,'TCL_LIBRARY':''};env.pop('TCL_LIBRARY')
def f(t):
    global n;n+=1;p=f'{D}/p{n}.tcl';open(p,'w').write(t);return p
def tc(v,t):
    p=subprocess.run([f'{B}tclsh{v}',f(t)],capture_output=True,text=True,timeout=30);return p.stdout+('' if p.returncode==0 else 'ERR '+p.stderr.split('\n')[0]+'\n')
def rt(x,b,v,t):
    c=[B+('tclvm-' if x=='vm' else 'run_script-')+b,'--tcl-version',v]
    p=subprocess.run(c+[f(t)],capture_output=True,text=True,timeout=60);return p.stdout+('' if p.returncode==0 else 'ERR '+(p.stderr.strip().split('\n') or [''])[0]+'\n')
def diag(b,t,v='8.6'):
    r=subprocess.run([B+'tcl-'+b,'diag','--dialect','tcl'+v,f(t)],capture_output=True,text=True);assert 'diagnostics=' in r.stdout+r.stderr
    return sorted((int(m[1]),m[2]) for m in re.finditer(r'\.tcl:(\d+):\d+: \w+ +([A-Z]+\d+)',r.stdout))
def opt(b,t,*a):
    o=f(t)+'.out';r=subprocess.run([B+'tcl-'+b,*a,f(t)],capture_output=True,text=True);return r.stdout
R=[]
def add(i,name,test):R.append((i,name,test))
def codes(t,want,no,v='8.6'):return lambda b:(lambda d:all(x in d for x in want) and not any(x in d if isinstance(x,tuple) else x in {c for _,c in d} for x in no))(diag(b,t,v))
def same(t,v,*a):return lambda b:(lambda o:o.strip()!='' and tc(v,o)==tc(v,t))(opt(b,t,*a))
def rts(t,vs=('8.5','8.6','9.0','9.1')):return lambda b:all(rt(x,b,v,t)==tc(v,t) for v in vs for x in ('vm','rs'))
# 3574 lost W210/W213
for k,c in (('switch','switch $t $body'),('if','if {$t eq "a"} $body')):
    for u in ('catch {unset f}','unset -nocomplain f'):
        t='proc m {n t body} {\n    for {set i 0} {$i < $n} {incr i} {\n        %s\n        puts $f\n        set r [%s]\n    }\n    return $r\n}\nputs [catch {m 2 a {a {set f 1}}} e]:$e\n'%(u,c)
        add(3574,k+' '+u,codes(t,[(4,'W210')],[]))
add(3574,'control: read after the script is silent',codes('proc m {n t body} {\n for {set i 0} {$i < $n} {incr i} {\n  catch {unset f}\n  set r [switch $t $body]\n  puts $f\n }\n}\nm 1 a {a {set f 1}}\n',[],['W210']))
# 3669
g='proc g {a} {return $a}\n'
for c,k in (('puts [eval g]','E002'),('puts [time [list g]]','E002'),('puts [if 1 g]','E002'),('puts [uplevel #0 [list g 1 2]]','E003'),('set x [catch [list g 1 2] e]','E003'),('namespace eval n {proc f a {}}\nputs [namespace eval n f]','E002')):
    add(3669,c.split('\n')[-1],codes(g+c+'\n',[(1+len(c.split('\n')),k)],[]))
add(3669,'control: right calls',codes(g+'puts [eval g 1]\nputs [uplevel #0 [list g 1]]\nputs [if 1 {g 2}]\n',[],['E002','E003']))
# 3716 3724
fill='proc fill {varName} {\n    upvar 1 $varName v\n    set v 1\n}\n'
for s in ('after 2000 {foo 1}','bind . <1> {foo 1}','trace add variable zz write {foo 1}','fileevent stdin readable {foo 1}'):add(3716,s,codes(fill+'fill id\nputs $id\n'+s+'\n',[],['W210']))
add(3716,'control: a real unset read',codes(fill+'puts $id\nafter 2000 {foo 1}\n',[(5,'W210')],[]))
for s in ('if {[catch $script err]} {puts "f: $err"}','catch $script','set rc [catch $script msg]','append out [subst $script]','set r [eval $script]'):
    add(3724,'loop '+s,codes('proc run {script} {\n foreach i {1 2} {\n  %s\n }\n puts $total\n}\nrun {incr total}\n'%s,[],['W210']))
    add(3724,'plain '+s,codes('proc run {script} {\n %s\n puts $total\n}\nrun {incr total}\n'%s,[],['W210']))
add(3724,'control',codes('proc run {} {\n catch {puts x}\n puts $total\n}\n',[(3,'W210')],[]))
# 3675 (htmlparse of Tcllib stands in as a stub package command)
t='package require htmlparse\nset total 4\nset which total\nhtmlparse::parse -cmd list -incvar $which {<b>x</b>}\nputs $total\n'
add(3675,'default keeps the read',lambda b,t=t:'puts $total' in opt(b,t,'opt') and 'set total 4' in opt(b,t,'opt'))
add(3675,'full keeps both',lambda b,t=t:'puts $total' in opt(b,t,'opt','--profile','full') and 'set total 4' in opt(b,t,'opt','--profile','full'))
# 3720
L='{n {upvar 2 $n v; return $v}}'
for k,c in (('global','set ::lam %s\nproc g nm {apply $::lam $nm}\nproc p x {\n set loc 5\n puts [g loc]\n}\np 1\n'%L),('param','proc h {f nm} {apply $f $nm}\nproc p x {\n set loc 5\n puts [h {n {upvar 2 $n v; return $v}} loc]\n}\np 1\n'),('list','proc g nm {apply [list n {upvar 2 $n v; return $v}] $nm}\nproc p x {\n set loc 5\n puts [g loc]\n}\np 1\n'),('dict','set ::d [dict create f %s]\nproc g nm {apply [dict get $::d f] $nm}\nproc p x {\n set loc 5\n puts [g loc]\n}\np 1\n'%L),('lmap','set ::lam %s\nproc g nm {lmap i 1 {apply $::lam $nm}}\nproc p x {\n set loc 5\n puts [g loc]\n}\np 1\n'%L)):
    for a in (('opt',),('opt','--profile','full'),('minify','--aggressive')):add(3720,k+' '+' '.join(a),same(c,'8.6',*a));add(3720,k+' 9.0 '+' '.join(a),same(c,'9.0',*a))
# 3721
for k,c in (('eval','proc g nm {set s {upvar 1 $nm v; set v}; eval $s}'),('uplevel0','proc g nm {set s {upvar 1 $nm v; set v}; uplevel 0 $s}'),('if','proc g nm {set s {upvar 1 $nm v; set v}; if 1 $s}'),('up1','proc g nm {set s [list set $nm]; uplevel 1 $s}')):
    c+='\nproc p x {\n set loc 5\n puts [g loc]\n}\np 1\n'
    for a in (('minify','--compact'),('minify','--aggressive')):add(3721,k+' '+a[1],same(c,'8.6',*a))
# 3726
import time
def quick(t,*a):
    def r(b):
        s=time.time();opt(b,t,*a);return time.time()-s<1.5
    return r
t='proc f0 {x y z} {\n  foreach i $x {f0 $z [file normalize $x] $z}\n  f0 [string length $z] "x$x" [list a $x]\n  f0 [file normalize $y] /tmp $y\n}\nf0 x 3 $argv\n';add(3726,'opt under 1.5 s',quick(t,'opt'));add(3726,'diag under 1.5 s',quick(t,'diag'))
# 3719
t='array default set a 1\nproc p {} {upvar #0 a(x) e; puts [catch {set e} m]$m; incr e; puts $e}\np\n'+''.join(f'puts [catch {{array default {x}}} m]$m,$errorCode\n' for x in ('set b(x) 1','get b(x)','set nope::x 1','get nosuch'))+'set s 1; puts [catch {array default set s 1} m]$m,$errorCode\nproc q {} {global a; upvar 0 a(z) l; append l b; puts $l}\nq\nputs [lsort [array names a]]\n'
add(3719,'table',rts(t,('9.0','9.1')))
# 3728
for k,c in (('list if','eval [list if 1 $x]'),('if','if 1 $x'),('while','set i 0; eval [list while {[incr i] < 2} $x]'),('foreach','foreach i 1 $x'),('catch','catch $x r; error $r'),('bracket','eval [list if 1 "append ::log a; append ::log \\[b"]'),('braced','if 1 {append ::log a; append ::log "b}'),('switch','switch 1 [list 1 $x]')):
    add(3728,k,rts('set log {}\nset x {append ::log a; append ::log "b}\nputs [catch {%s} m]:$m:$log\n'%c))
# 3730
for k,c in (('upvar','proc p {} {upvar #0 gs(k) v; set v 3}'),('nsup','proc p {} {namespace upvar :: gs(k) v; set v 3}'),('global','proc p {} {global gs(k)}'),('link','proc p {} {upvar #0 ar(e) v; upvar 0 v(k) w; set w 1}')):add(3730,k,rts('set gs 1\nset ar(e) 1\n%s\nputs [catch p m]$m,$errorCode\n'%c))
# renames 3539 3617
def ren(files,at,new,main='main.tcl',refuse=False):
    def r(b):
        root=tempfile.mkdtemp(prefix='steward-rr');T={};mk=None
        for q,x in files.items():
            if '|' in x:mk=(q,x.index('|'));x=x.replace('|','',1)
            T[q]=x;open(f'{root}/{q}','w').write(x)
        o=subprocess.run([B+'tclsh8.6',main],cwd=root,capture_output=True,text=True);assert o.returncode==0,(at,o.stderr)
        s=lsp.S(b,root)
        for q in T:s.open(q,T[q])
        for q in T:s.settle(q)
        time.sleep(.3);e=s.rq('textDocument/rename',{'textDocument':{'uri':s.u(mk[0])},'position':lsp.pos(T[mk[0]],mk[1]),'newName':new});s.close()
        if not e or 'error' in e:return 'refused'
        N=lsp.apply(T,e,s)
        for q in N:open(f'{root}/{q}','w').write(N[q])
        p=subprocess.run([B+'tclsh8.6',main],cwd=root,capture_output=True,text=True);return (p.stdout,p.returncode)==(o.stdout,0)
    return r
def one(t):return {'main.tcl':t}
for k,t in (('import','namespace eval a {namespace export helper; proc |helper {} {return a}}\nnamespace eval c {namespace import ::a::helper; proc u {} {helper}}\nputs [c::u]\n'),('braced','proc {|helper} {} {return q}\nputs [helper]\n'),('eval','proc |helper {} {return q}\nputs [eval helper]\n'),('my','oo::class create Widget {method |draw {} {return d}; method two {} {return [my draw]2}}\nset w [Widget new]\nputs [$w draw][$w two]\n'),('nsvar','namespace eval pkg {variable |version 1}\nnamespace eval pkg {puts $version}\n')):add(3539,k,ren(one(t),k,'fresh'))
add(3539,'ensemble in another file',ren({'lib.tcl':'namespace eval e {proc |helper {} {return 1}; proc w {} {return [helper][e helper]}}\nproc out {} {return [e helper][::e::helper]}\n','main.tcl':'source lib.tcl\nnamespace eval e {namespace export helper; namespace ensemble create}\nputs [e helper][e::w][out]\n'},'ens','fresh'))
C='oo::class create C {method |m {} {return hi}}\n'
for k,t in (('get',C+'proc get {} {return [C new]}\nputs [[get] m]\n'),('make',"oo::class create A {method |m {} {return hi}}\noo::class create C {method make {} {return [A new]}}\nset c [C new]\nputs [[$c make] m]\n"),('dict',C+'set d [dict create a [C new]]\nputs [[dict get $d a] m]\n'),('super','oo::class create A {method t {} {my impl}}\noo::class create B {superclass A; method |impl {} {return b}}\nputs [[B new] t]\n'),('mixin','oo::class create X {method m {} {return x[next]}}\n'+C+'oo::define C mixin X\nputs [[C new] m]\n'),('forward',C+'set o [C new]\noo::objdefine $o forward f my m\nputs [$o f]\n'),('renmeth',C+'oo::define C renamemethod m q\nputs [[C new] q]\n'),('ivar','oo::class create A {variable |v; constructor {} {set v 1}; method g {} {return $v}}\noo::class create B {superclass A; variable v; method h {} {incr v}}\nset b [B new]; $b h\nputs [$b g]\n'),('varname','oo::class create A {variable |v; constructor {} {set v 1}; method g {} {return [set [my varname v]]}}\nputs [[A new] g]\n'),('unset','oo::class create A {variable |v; constructor {} {set v 1}; method g {} {unset v; info exists v}}\nputs [[A new] g]\n'),('nextto','oo::class create |A {method g {} {return a}}\noo::class create B {superclass A; method g {} {nextto A}}\nputs [[B new] g]\n'),('classarg','oo::class create |A {method g {} {return a}}\nproc mk {c} {$c new}\nputs [[mk A] g]\n')):add(3617,k,ren(one(t),k,'fresh'))
if __name__=='__main__':
    from concurrent.futures import ThreadPoolExecutor
    N,O=sys.argv[1:3];only=set(map(int,sys.argv[3:]))
    def do(r):
        x=[]
        for b in (N,O):
            try:x.append(r[2](b))
            except Exception as e:x.append(repr(e)[:90])
        return r[0],r[1],*x
    Q=[r for r in R if not only or r[0] in only];Z=[do(r) for r in Q if r[0]==3726]
    with ThreadPoolExecutor(6) as e:Z+=list(e.map(do,[r for r in Q if r[0]!=3726]))
    for i in sorted({z[0] for z in Z}):
        q=[z for z in Z if z[0]==i];ok=lambda k:sum(z[k] is True for z in q);print(i,len(q),'right',N,ok(2),O,ok(3),'refused',N,sum(z[2]=='refused' for z in q),O,sum(z[3]=='refused' for z in q),[(z[1],z[2]) for z in q if z[2] not in(True,'refused')][:6])
