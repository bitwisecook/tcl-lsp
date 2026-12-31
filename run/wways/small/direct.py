"""The routes of r2.py, but the class comes from `set o [A new]`, no return value: python3 direct.py SERVER 8.6"""
import sys,os;sys.path.insert(0,os.path.join(os.path.dirname(os.path.abspath(__file__)),'..','..','woren'))
from renlib import add,main,NEW
NEW[0]=lambda f,w:[('free','Zfresh' if w[0].isupper() else 'zfresh')]
C='oo::class create A {\n method sum {} {puts a}\n}\noo::class create B {\n method sum {} {puts b}\n}\nproc n1 {} {return o}\nproc quiet {args} {}\nproc seti {n v} {uplevel 1 [list set $n $v]}\nproc setu {n v} {upvar 1 $n x; set x $v}\nproc remake {p} {$p destroy; B create $p}\nproc recl {p} {oo::objdefine $p class B}\nproc run {s} {uplevel 1 $s}\n'
N={'foreach-name':'foreach $n [list [B new]] {}','foreach-call':'foreach [n1] [list [B new]] {}','lmap-name':'lmap $n [list [B new]] {}','foreach-plain':'foreach o [list [B new]] {}','set-name':'set $n [B new]','set-bracket':'quiet [set $n [B new]]','set-nested':'set z [string length [set $n [B new]]]','lassign-name':'lassign [list [B new]] $n','lassign':'lassign [list [B new]] o','upvar0-name':'upvar 0 $n q; set q [B new]','upvar0':'upvar 0 o q; set q [B new]','dictfor':'dict for {k o} [list 1 [B new]] {}','scan':'scan [B new] %s o','lset':'lset o [B new]','regexp':'regexp {.*} [B new] o','helper-uplevel':'seti o [B new]','helper-upvar':'setu o [B new]','helper-name':'setu $n [B new]','eval-str':'set s {set o [B new]}; eval $s','eval-list':'eval [list set $n [B new]]','run':'run {set o [B new]}','eval-bracket':'quiet [eval {set o [B new]}]','catch-name':'catch {set $n [B new]}',
'again-foreach':'foreach p [list $o] {$p destroy; B create $p}','again-list':'set p [lindex [list $o] 0]; $p destroy; B create $p','again-var':'set p $o; $p destroy; B create $p','again-self':'$o destroy; B create $o','again-arr':'set h(k) $o; $h(k) destroy; B create $h(k)','again-helper':'remake $o','again-rename':'rename $o {}; B create $o','class-foreach':'foreach p [list $o] {oo::objdefine $p class B}','class-self':'oo::objdefine $o class B','class-var':'set p $o; oo::objdefine $p class B','class-helper':'recl $o','again-name':'::ob destroy; B create ::ob','name-swap':'rename ::ob ::oz; B create ::ob'}
for n,w in N.items():
    a='set n o\nset o [A create ::ob]\n';z='\n$o sum\n'
    add('one-'+n,C+a+w+z,'sum')
    add('two-'+n,'--- lib.tcl\n'+C+'--- main.tcl\nsource [file join [file dirname [info script]] lib.tcl]\n'+a+w+z,'sum')
    add('proc-'+n,C+'proc go {} {\n'+(a+w+z).replace('\nset h','\nset h')+'}\ngo\n','sum')
    add('if-'+n,C+a+'if {[llength $n]} {'+w+'}'+z,'sum')
if os.environ.get('PART'):
    import renlib;i,k=map(int,os.environ['PART'].split('/'));K=sorted(renlib.P);[renlib.P.pop(x) for x in K if K.index(x)%k!=i]
if __name__=='__main__':main()
