import subprocess,sys,itertools
T='/usr/local/bin/tclsh8.6'
H={'my':('oo::class create A {method show {v} {upvar 1 $v z; puts $z}\nmethod f {n} {%s; return x}}\nputs [catch {[A new] f 1} m]$m\n','my show %v'),
'self':('oo::class create A {method show {v} {upvar 1 $v z; puts $z}\nmethod f {n} {%s; return x}}\nputs [catch {[A new] f 1} m]$m\n','[self] show %v'),
'up':('proc p {n} {upvar 1 $n x; puts $x}\nproc f {n} {%s; return x}\nputs [catch {f 1} m]$m\n','p %v'),
'cup':('proc p {n} {set c uplevel; $c 1 "puts \\$$n"}\nproc f {n} {%s; return x}\nputs [catch {f 1} m]$m\n','p %v'),
'lvl':('proc p {l n} {upvar $l $n x; puts $x; set x 0}\nproc f {n} {%s; return x}\nputs [catch {f 1} m]$m\n','p [expr {$n}] %v'),
'wr':('proc p {n} {upvar 1 $n x; append x w}\nproc f {n} {%s; return $k$j}\nputs [catch {f 1} m]$m\n','p %v')}
N={'lit':'%c','var':'set nm k; %d','fe':'foreach nm {k j} {%d}','ifv':'if {$n} {set nm k} else {set nm j}; %d','fe2':'foreach {q nm} {1 k 2 j} {%d}','lst':'set l {k j}; %e','sw':'switch $n {1 {set nm k} default {set nm j}}; %d','cat':'set nm [string index kj 0]; %d'}
S={'one':'set k 5; set j 6','if':'if {$n} {set k 7} else {set k 8}; set j $k','two':'set k 6; if {$n} {set k 7}; set j $n','sw':'set j 1; switch $n {1 {set k 3} default {set k 4}}','lp':'set j 0; foreach k {1 2} {set j $k}','ex':'set k 0; set j 1; expr {$n || [set k 2]}; expr {$n ? 5 : [set j 2]}','tern':'set j 0; set k [expr {$n > 5 && [set j 2]}]','ch':'set a $n; set k $a; set j $k'}
import time
c=0;bad={}
for (h,(x,y)),(n,z),(s,w) in itertools.product(H.items(),N.items(),S.items()):
    p=x.replace('%s',w+'; '+z.replace('%c',y.replace('%v','k')).replace('%d',y.replace('%v','$nm')).replace('%e',y.replace('%v','[lindex $l 0]')))
    if c%2 and 0: continue
    k=f'{h}.{n}.{s}';open(k+'.tcl','w').write(p);R=lambda f:subprocess.run([T,f],capture_output=True,text=True).stdout
    o=R(k+'.tcl');c+=1
    for b in sys.argv[1:]:
        for m in (['opt','--profile','full'],['minify','--aggressive']):
            open('o.tcl','w').write(subprocess.run(['../../../bin/tcl-'+b]+m+['--dialect','tcl8.6',k+'.tcl'],capture_output=True,text=True).stdout)
            if R('o.tcl')!=o:bad.setdefault((b,m[0]),[]).append(k)
print(c,{k:(len(v),v[:14]) for k,v in bad.items()})
