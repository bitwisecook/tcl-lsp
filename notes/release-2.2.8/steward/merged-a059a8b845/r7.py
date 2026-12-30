# own cases for the runtime issues of pull request 7 that show no program: tclsh against both runtimes
import subprocess,os,sys
B=os.path.expanduser(os.environ.get('STEWARD','~/src/tcl-lsp-steward')+'/bin/');SH=os.environ.get('TCLSH',B+'tclsh');W='/tmp/steward-r7';os.makedirs(W,exist_ok=True);os.chdir(W)
A=('8.5','8.6','9.0');O=('8.6','9.0');N=('9.0',);C=[]
def c(i,n,t,v=A):C.append((i,n,t,v))
c(3519,'mapkey','puts [dict map {k v} {a 1 b 2} {append k x; incr v}]\n',O)
c(3519,'mapunset','puts [catch {dict map {k v} {a 1} {unset k; set v}} m]:$m\n',O)
c(3519,'mapbreak','puts <[dict map {k v} {a 1 b 2} {if {$k eq "b"} break; set v}]>\nputs [dict map {k v} {a 1 b 2} {if {$k eq "a"} continue; set v}]\n',O)
c(3519,'withinfo','proc p {} {\n  set d {a 1}\n  dict with d {\n    error boom\n  }\n}\ncatch p\nputs $::errorInfo\n')
c(3519,'updinfo','proc p {} {\n  set d {a 1}\n  dict update d a x {\n    error boom\n  }\n}\ncatch p\nputs $::errorInfo\n')
c(3519,'filterinfo','catch {dict filter {a 1} script {k v} {\n  error boom}}\nputs $::errorInfo\n')
c(3519,'filteryield','proc c {} {dict filter {a 1} script {k v} {yield 1}}\nputs [catch {coroutine x c} m]:$m\n',O)
c(3519,'alias','proc pr {a b} {}\ninterp alias {} av {} pr 1\nputs [catch {av} m]:$m\nputs [catch {av 1 2} m]:$m\n')
c(3519,'aliastrace','proc pr {a b} {return $a$b}\ninterp alias {} av {} pr 1\ntrace add execution pr enter {apply {{args} {puts T:$args}}}\nputs [av 2]\n')
c(3530,'errtrace','proc inner {} {yield 1; error boom}\nproc body {} {inner}\ncoroutine c body\ncatch c\nputs $::errorInfo\n',O)
for k,s in {'time':'time {yield 1}','lsort':'lsort -command {apply {{a b} {yield 1; return 0}}} {b a}','interp':'interp eval {} {yield 1}'}.items():
    c(3530,k,'proc b {} {%s}\nputs [catch {coroutine c b} m]:$m\n'%s,O)
c(3530,'tail','proc t args {puts [info level]:$args}\noo::class create C {method m {} {tailcall t a}; method n {i} {if {$i} {tailcall my n [expr {$i-1}]}; return done}}\nset o [C new]\n$o m\nputs [$o n 5000]\n',O)
c(3530,'tailcatch','proc t {} {return T}\noo::class create C {method m {} {uplevel 1 {}; catch {tailcall t}; return M}}\nputs [[C new] m]\n',O)
c(3530,'deep','oo::class create C {method d {i} {if {$i} {my d [expr {$i-1}]} else {return bottom}}}\nputs [[C new] d 450]\n',O)
c(3530,'leave','oo::class create C {method m {} {return 1}}\nset o [C create ob]\ntrace add execution ob leave {apply {{args} {error bad}}}\nputs [catch {ob m} m]:$m\nputs $::errorInfo\n',O)
c(3530,'computed','set i if\ncatch {$i {[error x]} {}}\nputs $::errorInfo\nset w while\ncatch {$w {[error y]} {}}\nputs $::errorInfo\n')
c(3530,'self','puts [catch {self} m]:$m\n')
c(3622,'all','oo::class create A {method m x {}}\noo::define A classmethod c {} {return cm}\nputs [A c]\noo::singleton create One\nputs [expr {[One new] eq [One new]}]\noo::abstract create Abs\nputs [catch {Abs new} m]:$m\noo::define A initialise {variable z 1}\nputs [info class definitionnamespace oo::class]\n',N)
c(3622,'priv','oo::class create A {private method p {} {return P}; method q {} {return [my p]}}\nputs [info class methods A -scope private]|[info class methods A -private]|[[A new] q]\nputs [catch {[A new] p} m]\nputs [lsort [info commands ::oo::*]]\nputs [lsort [info class methods oo::class -private]]\n',N)
c(3622,'defns','oo::class create M {superclass oo::class; definitionnamespace -class ::md}\nnamespace eval ::md {proc hello {} {puts hi}}\nputs [info class definitionnamespace M -class]\n',N)
c(3000,'strings','set b [binary format c* {65 66 200 67}]\nputs [string first \\xc8 $b],[string last C $b],[string length $b],[string index $b end]\nputs [string replace $b 1 2 xy]\nset l [list a {b c} d]\nputs [string length $l],[string first b $l],[string index $l 3],[string replace $l 0 0 Z]\nset i 0x1F; incr i 0; puts [string length $i],[string index $i 0]\nset n 0x1F; expr {$n+1}; puts [string length $n],[string first 1 $n],[string last F $n]\nputs [string first {} abc],[string last {} abc],[string first a {}]\nputs [string first b abcb 2],[string last b abcb 2],[string first b abcb -5]\n')
c(3000,'edges','foreach a {-1 0 end end-1 5 end+1} {puts <[string index abc $a]>,<[string replace abc $a end X]>,<[string range abc $a end]>}\n')
c(3008,'frame','proc p {} {\n  set f [info frame 0]\n  list [dict get $f type] [dict get $f line] [dict get $f cmd]\n}\nputs [p]\nputs [apply {{} {set f [info frame 0]; dict get $f line}}]\nputs [uplevel 0 {dict get [info frame 0] line}]\n')
c(3008,'script','set f [open s1.tcl w]; puts $f {puts [file tail [info script]]; proc q {} {file tail [info script]}; puts [q]; error inner}; close $f\nputs [catch {source s1.tcl} m]:$m\nputs [string map [list [pwd]/ {}] $::errorInfo]\nputs [file tail [info script]]\n')
c(3008,'coro','proc b {} {\n  yield [dict get [info frame 0] line]\n  return [dict get [info frame 0] line]\n}\nputs [coroutine c b]\nputs [c]\n',O)
c(3008,'meth','oo::class create C {\n  method m {} {\n    set f [info frame 0]\n    list [dict get $f type] [dict get $f line] [dict get $f method]\n  }\n}\nputs [[C new] m]\n',O)
c(3008,'meta','oo::class create Meta {superclass oo::class; constructor {b} {next $b}}\nMeta create K {method m {} {set f [info frame 0]; list [dict get $f type] [dict get $f line]}}\nputs [[K new] m]\n',O)
c(3008,'child','set i [interp create]\nputs [interp eval $i {proc p {} {\n dict get [info frame 0] line}; p}]\nputs [interp eval $i {catch {nosuch 1} m; set m}]\n')
c(3008,'nofile','puts [catch {source /no/such.tcl} m]:$m:$errorCode\n')
c(2998,'env','set env(ZZ) 1; puts [info exists env(ZZ)],[exec sh -c {echo $ZZ}]\nunset env(ZZ); puts [info exists env(ZZ)],[exec sh -c {echo x$ZZ}]\nputs [catch {set env(nope)} m]:$m\n')
c(2998,'uni','puts [string length \\u00e9\\u4e2d],[string toupper \\u00e9],[string is alpha \\u4e2d],[string totitle \\u01c6x]\nputs [scan \\u4e2d %c],[format %c 20013]\nputs [string compare \\u00e9 e],[string equal -nocase \\u00c9 \\u00e9]\n')
c(2998,'unknown','proc ::unknown args {return U:$args}\nputs [nosuch 1 2]\nputs [catch {nosuch} m o]:$m:[dict get $o -code]\n')
c(2998,'bytes','puts [binary scan [binary format H4a3x2c 01ff ab 7] H4a3x2c a b c]:$a:[string length $b]:$c\nputs [string bytelength abc]\nset x [binary format I 258]; binary scan $x cccc a b c d; puts $a$b$c$d\n',('8.5','8.6'))
def r(a):
    try:p=subprocess.run(a,capture_output=True,timeout=25,stdin=subprocess.DEVNULL);return p.stdout.decode('utf8','replace')
    except subprocess.TimeoutExpired:return 'TIMEOUT'
tot={}
for i,n,t,vs in C:
    f=f'{i}-{n}.tcl';open(f,'w').write(t)
    for v in vs:
        w=r([SH+v,f])
        for b in sys.argv[1:]:
            for e,a in (('vm',[B+'tclvm-'+b,'--tcl-version',v,f]),('rs',[B+'run_script-'+b,'--quiet','--tcl-version',v,f])):
                if not os.path.exists(a[0]):continue
                k=(b,e);x=tot.setdefault(k,[0,[]]);x[0]+=1;g=r(a)
                if g!=w:
                    x[1].append(f'{i}-{n}-{v}')
                    if '-v' in os.environ.get('V','') and b==sys.argv[1]:print('---',i,n,v,e,'\n want',repr(w)[:330],'\n got ',repr(g)[:330])
for k,(n,bad) in tot.items():print(k,n,'runs, differ',len(bad),' '.join(bad))
