import subprocess,re,sys,os,time,shutil
B=os.path.expanduser(os.environ.get('STEWARD','~/src/tcl-lsp-steward')+'/bin/');W='/tmp/steward-d7';shutil.rmtree(W,ignore_errors=True);os.makedirs(W)
C=[]  # issue,name,{file:text},[(code,substr,want bool)],dialect
def c(i,n,t,w,d='tcl8.6',first=None):C.append((i,n,t if isinstance(t,dict) else {'a.tcl':t},w,d,first))
Y=lambda code,s='':(code,s,True)
N=lambda code,s='':(code,s,False)
T='package require tcltest\nnamespace import ::tcltest::*\n'
c(3106,'user','proc test {args} {puts hi}\ntest t1 {d} -body {puts $x}\n',[N('W210')])
c(3106,'override',T+'proc test {args} {puts hi}\ntest t1 {d} -body {puts $x}\n',[N('W210')])
c(3106,'ns','namespace eval n {proc test args {puts hi}; test t1 d -body {puts $x}}\n',[N('W210')])
c(3106,'unimp','test t1 {d} -body {puts $x}\n',[N('W210')])
c(3106,'keep',T+'test t1 {d} -body {puts $x}\n',[Y('W210',"'x'")])
c(3143,'elem',T+'test t1 {d} -body {regexp {a} a m(1); puts $m(2)}\n',[Y('W210','m(2)')])
c(3143,'ok',T+'test t1 {d} -body {regexp {a} a m(1); puts $m(1)}\n',[N('W210')])
for k in ('testConstraint foo 1','cleanupTests','makeFile a b','configure -verbose {}'):
    c(3147,k.split()[0],T+k+'\ntest t2 {d} -body {puts $x}\n',[Y('W210',"'x'")])
c(3593,'define','proc define {name params body} {\n    proc $name $params $body\n}\ndefine show {text} {\n    set line $text\n    puts $line\n}\nshow hello\n',[N('W210')])
c(3593,'evals','proc run {body} {uplevel 1 $body}\nrun {puts $text}\n',[Y('W210','text')])
c(3615,'short','oo::class create C {\n    constr {} {puts made}\n    meth speak {} {puts $undefined}\n}\n[C new] speak\n',[Y('W210','undefined')])
c(3615,'qual','oo::class create C {\n    ::oo::define::method speak {} {puts $undefined}\n}\n[C new] speak\n',[Y('W210','undefined')])
c(3616,'loop','oo::class create C {}\nforeach n {red green} { oo::define C method $n {} [list return $n] }\nputs [[C new] red]\n',[N('W308')])
c(3616,'string','set b {method red {} {return 1}}\noo::class create C $b\nputs [[C new] red]\n',[N('W308')])
c(3616,'args','oo::class create C {}\nset a {method red {} {return 1}}\noo::define C {*}$a\nputs [[C new] red]\n',[N('W308')])
c(3616,'self','oo::class create C {constructor {} {oo::define [self class] method red {} {return 1}}}\nputs [[C new] red]\n',[N('W308')])
c(3616,'infoself','oo::class create C {constructor {} {oo::define [info object class [self]] method red {} {return 1}}}\nputs [[C new] red]\n',[N('W308')])
c(3616,'created','oo::define [oo::class create C] method red {} {return 1}\nputs [[C new] red]\n',[N('W308')])
c(3616,'helper','proc add {cls m} {oo::define $cls method $m {} {return 1}}\noo::class create C {}\nadd C red\nputs [[C new] red]\n',[N('W308')])
c(3616,'meta','oo::class create M {superclass oo::class; constructor {body} {oo::define [self] $body}}\nM create C {method red {} {return 1}}\nputs [[C new] red]\n',[N('W308')])
c(3616,'objself','oo::class create C {constructor {} {oo::objdefine [self] method red {} {return 1}}}\nputs [[C new] red]\n',[N('W308')])
c(3616,'unknown','oo::class create C {}\nset o [C new]\noo::objdefine $o method red {} {return 1}\n$o blue\n',[Y('W308','blue')])
c(3616,'keep','oo::class create C {method a {} {}}\n[C new] blue\n',[Y('W308','blue')])
sh={'shape.tcl':'namespace eval ::shape::types {}\nproc ::shape::wrap {v} {return <$v>}\nproc ::shape::add {ns} {namespace eval $ns {namespace import ::shape::wrap}}\nnamespace eval ::shape {namespace export wrap}\nsource [file join [file dirname [info script]] types.tcl]\n::shape::add ::shape::types\nputs [::shape::types::make 1]\n','types.tcl':'proc ::shape::types::make {v} {return [wrap $v]}\n','html.tcl':'proc wrap {content gi} {return "<$gi>$content</$gi>"}\n'}
c(3628,'A',sh,[N('E002')])
c(3628,'A2',{'a.tcl':'source [lindex $argv 0]\nreport info started\n','b.tcl':'proc report {msg} {puts $msg}\n'},[N('E003')])
c(3628,'B',{'a.tcl':'oo::class create B {variable n; method g {} {return $n}}\n[B new] g\n','b.tcl':'oo::class create B {variable n; constructor {} {set n 1}; method h {} {}}\n[B new] h\n'},[Y('W210',"'n'")])
c(3628,'keep',{'a.tcl':'report info started\n','b.tcl':'proc report {msg} {puts $msg}\n'},[Y('E003','report')])
c(3651,'rename','namespace eval ::m {proc other args {return O$args}}\nnamespace eval ::n {\nrename ::m::other ::n::set\nproc p {} {set r [catch {set zz} m]; return $m}\nproc q {} {puts [set zz]}\n}\nputs [::n::p]\n::n::q\n',[N('W210','zz')])
c(3651,'proc','namespace eval ::n {proc set args {return O}\nproc q {} {puts [set zz]}\n}\n::n::q\n',[N('W210','zz')])
c(3651,'keep','namespace eval ::n {proc q {} {puts [set zz]}}\n::n::q\n',[Y('W210','zz')])
c(3663,'info','if {[catch {error boom} msg]} {\n    puts $errorInfo\n}\n',[N('W210')])
c(3663,'code','catch {expr {1/0}} msg\nputs $errorCode\n',[N('W210')])
c(3663,'keep','catch {set y 1}\nputs $errorInfo\n',[Y('W210','errorInfo')])
c(3663,'84','catch {set y 1}\nputs $errorInfo\n',[N('W210')],'tcl8.4')
c(3671,'calls','package require math::linearalgebra\npackage require sha1\npackage require fileutil\npackage require yaml\nputs [math::linearalgebra::mkVector 3]\nputs [sha1::hmac -hex -key k -- message]\nfileutil::writeFile -encoding utf-8 -translation lf /tmp/z.txt hello\nputs [yaml::yaml2dict -m:true {1 {true yes}} {a: yes}]\n',[N('E002'),N('E003')])
c(3671,'few','package require math::linearalgebra\nputs [math::linearalgebra::mkVector]\n',[Y('E002','mkVector')])
F=['set d {k 1}; dict with d {set y 1}; list $y','set d {k 1}; dict update d k i {set y 1}; list $y','time {set y 1}; list $y','set names x; foreach $names {1} {list $x}; list $x','set v 1; foreach x {} {unset v}; list $v','if 1 {upvar 0 v w}; set w 1; list $v']
for k,b in enumerate(F):c(3677,'false%d'%k,'proc p {} {%s}\np\n'%b,[N('W210')])
c(3677,'nested','proc p {} {time {time {set y 1}}; list $y}\np\n',[N('W210')])
c(3677,'found','proc p {} {set v 1; if 1 {upvar 0 v w}; unset v; list $w}\n',[Y('W210',"'w'")])
c(3677,'late','proc p {} {list $w; set v 1; upvar 0 v w}\n',[Y('W210',"'w'")])
c(3677,'unsetg','proc p {} {set ::g 1; upvar #0 g w; unset ::g; list $w}\n',[Y('W210',"'w'")])
c(3677,'dwith','proc p {} {dict with missing {list ok}}\n',[Y('W210','missing')])
c(3677,'arr','proc p {} {set a(k) 1; unset a(k); array set a {}; list $a(k)}\n',[Y('W210','a(k)')])
c(3673,'root','catch {namespace eval :: {open /no/such; set x 1}}\nputs $x\n',[Y('W210',"'x'")])
c(3673,'q','catch {namespace eval q {open /no/such; set ::x 1}}\nputs $x\n',[Y('W210','x')])
c(3673,'up','namespace eval q {catch {uplevel #0 {open /no/such; set x 1}}}\nputs $x\n',[Y('W210',"'x'")])
c(3673,'okns','catch {namespace eval :: {set x 1}}\nputs $x\n',[N('W210')])
c(3673,'okup','catch {uplevel #0 {set x 1}}\nputs $x\n',[N('W210')])
c(3673,'okfirst','catch {namespace eval :: {set x 1; open /no/such}}\nputs $x\n',[N('W210')])
c(3673,'plainif','if {[catch {open /nx; set x 1}]} {puts bad}\nputs $x\n',[Y('W210',"'x'")])
for w,(b,q) in {'caller':('uplevel 1 $s',True),'own':('eval $s',True),'global':('uplevel #0 $s',True)}.items():
    c(2551,w,'proc t {l s} {%s}\nt a {string lengthh abc; string length}\n'%b,[Y('E002','string length')])
c(2551,'ownlocals','proc t {l s} {eval $s}\nproc c {} {set loc 1; t a {puts $loc}}\n',[Y('W210','loc')])
c(2551,'callerlocals','proc t {l s} {uplevel 1 $s}\nproc c {} {set loc 1; t a {puts $loc}}\n',[N('W210','loc')])
# optimiser: tclsh before == after, with the shown text
O=[(3639,'if1','if 1 {puts [expr {(1.50)}]}\n'),
(3681,'trace','proc run {c name1 name2 op} {expr $c}\nset x 5\ntrace add variable ::tv write {run {[set ::x 9]}}\nset ::tv 1\nif {$x == 5} {puts still} else {puts changed}\n'),
(3681,'local','proc run {c name1 name2 op} {uplevel 1 {}; expr $c}\nproc m {} {set x 5\ntrace add variable ::tv write {run {[uplevel 1 {set x 9}]}}\nset ::tv 1\nif {$x == 5} {puts still} else {puts changed}}\nm\n'),
(3691,'a','proc p {x} {set b 7; set c [expr {$x ? 0x1F ? (1e3) : $b > 1 : (1.0)}]; append c z; return $c}\nputs [p 1]\n'),
(3691,'b','proc p {x} {set b 7; set c [expr {$x ? 0x1F ? ("0x1F") : $b > 1 : (1.0)}]; append c z; return $c}\nputs [p 1]\n'),
(3691,'c','proc p {} {set b 7; set c [expr {(1.50) ? ( 0x1F ) : (({})) ? $b : 1 - 3}]; append c z; return $c}\nputs [p]\n')]
for k,s in {'expr':'expr $c','if':'if $c {}','while':'while $c break','for':'for {} $c {} break','subst':'subst $c','sete':'set q [expr $c]'}.items():
    O.append((3684,k,'proc main {} {\n    set x 5\n    apply {{c} {%s}} {[uplevel 1 {set ::seen $x}]}\n    set x 6\n    puts $x$::seen\n}\nmain\n'%s))
def run(a,t=60):
    try:
        r=subprocess.run(a,capture_output=True,text=True,timeout=t);return r.returncode,r.stdout,r.stderr
    except subprocess.TimeoutExpired:return 'TIME','',''
for b in sys.argv[1:]:
    bad=[];n=0
    for i,name,files,want,d,_ in C:
        p=f'{W}/{i}.{name}';os.makedirs(p,exist_ok=True)
        for f,t in files.items():open(f'{p}/{f}','w').write(t)
        rc,o,e=run([B+'tcl-'+b,'diag','--dialect',d]+[f'{p}/{f}' for f in files])
        L=[l for l in o.splitlines() if re.search(r': \w+ +[A-Z]\d+ ',l)]
        for code,s,yes in want:
            n+=1
            if any(f' {code} ' in l and s in l for l in L)!=yes or rc=='TIME':bad.append((i,name,code,'missing' if yes else 'false'))
    for i,name,t in O:
        for prof in ('full','aggressive'):
            for v in ('8.4','8.5','8.6','9.0','9.1'):
                if i==3684 and v=='8.4':continue
                p=f'{W}/o.tcl';open(p,'w').write(t);x=run([B+'tclsh'+v,p])
                rc,o,e=run([B+'tcl-'+b,'opt','--profile',prof,'--dialect','tcl'+v,p]);open(W+'/r.tcl','w').write(o);y=run([B+'tclsh'+v,W+'/r.tcl']);n+=1
                if x[:2]!=y[:2]:bad.append((i,name,prof,v,x[1],y[1]))
    open(W+'/p.tcl','w').write('proc p } {t {}"" "}$c$x\n')
    for s in ('diag','opt'):
        rc,o,e=run([B+'tcl-'+b,s,'--dialect','tcl8.6',W+'/p.tcl']);n+=1
        if 'panicked' in e+o:bad.append((3683,s,'panic'))
    print('==',b,n,'checks, wrong',len(bad),sorted({x[0] for x in bad}));[print('  ',x) for x in bad]
    # speed
    s='x'
    for _ in range(20):s='[list '+s+']' if s!='x' else '[list x]'
    open(W+'/n.tcl','w').write('proc p {} {set x '+s+'}\n')
    for k in (500,1000):open(W+f'/m{k}.tcl','w').write(''.join('proc p%d {a b} {return [list $a $b %d]}\n'%(j,j) for j in range(k)))
    open(W+'/mc.tcl','w').write(''.join('proc proc%d {aa bb} {return [list $aa $bb %d]}\nputs [proc%d 1 2]\n'%(j,j,j) for j in range(500)))
    for l,a in (('3657 nest20 diag',['diag',W+'/n.tcl']),('3657 500',['diag',W+'/m500.tcl']),('3657 1000',['diag',W+'/m1000.tcl']),('2969 minify 500',['minify','--aggressive',W+'/mc.tcl'])):
        t=time.time();r=run([B+'tcl-'+b]+a,150);print('  ',l,r[0],round(time.time()-t,2),'s')
