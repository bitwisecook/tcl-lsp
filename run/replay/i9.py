# i9.py NAME...: replay of the issues of pull request 9
import subprocess,sys,os,time
sys.path.insert(0,'/tmp');B=os.path.expanduser(os.environ.get('STEWARD','~/src/tcl-lsp-steward')+'/bin/');W='/tmp/steward-i9';os.makedirs(W,exist_ok=True)
import importlib.util as u;sp=u.spec_from_file_location('i6','/tmp/steward-i6.py');i6=u.module_from_spec(sp);sp.loader.exec_module(i6);i6.D.clear();d=i6.d
F='proc fill {varName} {\n    upvar 1 $varName v\n    set v 1\n}\nfill id\nputs $id\n'
for n,x in {'after':'after 2000 {foo 1}','bind':'package require Tk\nbind . <1> {foo 1}','trace':'trace add variable z write {foo 1}','fe':'fileevent stdin readable {foo 1}'}.items():d(3716,n,F+x+'\n','','W210')
d(3716,'control','proc fill {n} {list 1}\nfill id\nputs $id\nafter 2000 {foo 1}\n','W210@3')
for n,x in {'ifcatch':'if {[catch $script err]} {puts "failed: $err"}','catch':'catch $script','setcatch':'set rc [catch $script msg]','subst':'append out [subst $script]','eval':'set r [eval $script]'}.items():
    d(3724,n,'proc run {script} {\n    foreach i {1 2} {\n        '+x+'\n    }\n    puts $total\n}\nrun {incr total}\n','','W210')
    d(3724,n+' plain','proc run {script} {\n    '+x+'\n    puts $total\n}\nrun {incr total}\n','','W210')
    if n!='eval':d(3724,n+' before','proc run {script} {\n    puts $total\n    '+x+'\n}\nrun {incr total}\n','W210@2')
d(3724,'unset','proc run {script} {\n    catch $script\n    unset -nocomplain total\n    puts $total\n}\nrun {incr total}\n','W210@4')
d(3724,'literal','proc run {} {\n    catch {incr other}\n    puts $total\n}\nrun\n','W210@3')
P=[]
def p(i,n,t,v=('8.5','8.6','9.0','9.1')):P.append((i,n,t,v))
L='set ::lam {n {upvar 2 $n v; return $v}}\n';T='proc p x {\n    set loc 5\n    puts [g loc]\n}\np 1\n'
p(3720,'var',L+'proc g nm {apply $::lam $nm}\n'+T);p(3720,'param',L+'proc h {f nm} {apply $f $nm}\nproc g nm {h $::lam $nm}\n'.replace('{n {upvar 2','{n {upvar 3')+T);p(3720,'list','proc g nm {apply [list n {upvar 2 $n v; return $v}] $nm}\n'+T)
p(3720,'dict','set d [dict create f {n {upvar 2 $n v; return $v}}]\nproc g nm {apply [dict get $::d f] $nm}\n'+T);p(3720,'lmap',L+'proc g nm {lmap i {1} {apply $::lam $nm}}\n'+T,('8.6','9.0','9.1'))
p(3721,'eval','proc g nm {set s {upvar 1 $nm v; set v}; eval $s}\n'+T,('8.4','8.6','9.1'));p(3721,'uplevel','proc g nm {set s [list set $nm]; uplevel 1 $s}\n'+T,('8.4','8.6','9.1'));p(3721,'ctl','proc g nm {set s {set nm}; eval $s}\n'+T,('8.4','8.6','9.1'))
os.environ['TCLLIBPATH']=os.path.expanduser(os.environ.get('STEWARD','~/src/tcl-lsp-steward')+'/tcllib2.0')
S='package require htmlparse\nset total 4\nset which total\nhtmlparse::parse -cmd list -incvar $which {<b>x</b>}\nputs $total\n'
p(3675,'pkg',S,('8.6',));p(3675,'proc','package require htmlparse\nproc p {w} {\nset total 4\nhtmlparse::parse -cmd list -incvar $w {<b>x</b>}\nputs $total\n}\np total\n',('8.6',))
Q=[]
def q(i,n,t,v=('8.4','8.6','9.1'),e=('vm','rs')):Q.append((i,n,t,v,e))
X='set log {}\nset x {append ::log a; append ::log "b}\n';Y='set log {}\nset x {append ::log a; append ::log [b}\n'
for n,x in {'if':'eval [list if 1 $x]','while':'set i 0; eval [list while {[incr i] < 2} $x]','foreach':'eval [list foreach k 1 $x]','catch':'eval [list catch $x m2]; puts $m2','up':'uplevel #0 [list if 1 $x]','plain':'if 1 $x','eval':'eval $x'}.items():
    for a,b in (('q',X),('b',Y)):q(3728,n+a,b+'puts [catch {'+x+'} m]:$m:$log\n')
q(3728,'good','set log {}\nset x {append ::log a; append ::log "b"}\nputs [catch {eval [list if 1 $x]} m]:$m:$log\n')
for n,x in {'upvar':'upvar #0 gs(k) v','ns':'namespace upvar :: gs(k) v','global':'global gs(k)'}.items():
    for a,b in (('scalar','set gs 1\n'),('array','set gs(a) 1\n'),('none','')):q(3730,n+a,'set errorCode NONE\n'+b+'proc p {} {'+x+'; '+('set v 3' if n!='global' else 'set gs(k) 3')+'}\nputs [catch p m]$m,$errorCode\nputs [catch {array get gs} m]$m\n',('8.4','8.6','9.0','9.1') if n!='ns' else ('8.6','9.0','9.1'))
q(3719,'issue','array default set a 1\nproc p {} {upvar #0 a(x) e; puts [catch {set e} m]$m; incr e; puts $e}\np\nputs [catch {array default set b(x) 1} m]$m\nputs [catch {array default get b(x)} m]$m\nputs [catch {array default set nope::x 1} m]$m,$errorCode\nputs [catch {array default get nosuch} m]$m,$errorCode\nset s 1; puts [catch {array default set s 1} m]$m,$errorCode\n',('9.0','9.1'))
def run(c):
    try:r=subprocess.run(c,capture_output=True,text=True,timeout=20);return r.stdout,(r.returncode!=0)
    except subprocess.TimeoutExpired:return 'TIMEOUT',1
def main(b):
    bad=[(i,n,e) for j,(i,n,v,t,w,f) in enumerate(i6.D) if (e:=i6.ok(i6.diag(b,t,v,f'9-{j}'),w,f))];N=len(i6.D);f=W+'/a.tcl';g=W+'/b.tcl'
    for i,n,t,vs in P:
        for v in vs:
            open(f,'w').write(t);w=run([B+'tclsh'+v,f])
            for c in (['opt'],['opt','--profile','full'],['opt','--profile','aggressive'],['minify'],['minify','--compact'],['minify','--aggressive']):
                N+=1;o=subprocess.run([B+'tcl-'+b,*c,'--dialect','tcl'+v,f],capture_output=True,text=True,timeout=40).stdout;open(g,'w').write(o)
                if run([B+'tclsh'+v,g])!=w:bad.append((i,n,v,' '.join(c)))
    for i,n,t,vs,es in Q:
        for v in vs:
            open(f,'w').write(t);w=run([B+'tclsh'+v,f])
            for e in es:
                N+=1;o=run([B+'tclvm-'+b,'--tcl-version',v,f] if e=='vm' else [B+'run_script-'+b,'--quiet','--tcl-version',v,f])
                if o[0]!=w[0]:bad.append((i,n,v,e,w[0][:90],o[0][:90]))
    x='proc f0 {x y z} {\n  foreach i $x {f0 $z [file normalize $x] $z}\n  f0 [string length $z] "x$x" [list a $x]\n  f0 [file normalize $y] /tmp $y\n}\nf0 x 3 $argv\n';open(f,'w').write(x)
    for c in ('opt','diag'):
        N+=1;s=time.time();run([B+'tcl-'+b,c,f]);s=time.time()-s
        if s>1:bad.append((3726,c,round(s,1)))
    print('==',b,N,'cases, wrong',len(bad),sorted({x[0] for x in bad}));return bad
for k,b in enumerate(sys.argv[1:]):
    r=main(b)
    for x in r[:60]:print('  ',x)
