"""Forms left after the second repair of #3737: python3 r2.py SERVER 8.6 ; BREAK must be 0 (`mk` and `oth` as procedure names are ordinary renames, done in 10)"""
import sys,os;sys.path.insert(0,os.path.join(os.path.dirname(os.path.abspath(__file__)),'..','..','woren'))
import renlib;from renlib import add,main,NEW
NEW[0]=lambda f,w:[('free','Zfresh' if w[0].isupper() else 'zfresh')]
C='oo::class create A {\n method sum {} {puts a}\n}\noo::class create B {\n method sum {} {puts b}\n}\nproc n1 {} {return r}\nproc quiet {args} {}\n';U='set o [mk 1]\n$o sum\n'
P={
'foreach-name':'proc mk {c} {\n set n r\n set r [A new]\n foreach $n [list [B new]] {}\n return $r\n}\n'+U,
'foreach-name2':'proc mk {c} {\n set r [A new]\n foreach [n1] [list [B new]] {}\n return $r\n}\n'+U,
'foreach-plain':'proc mk {c} {\n set r [A new]\n foreach r [list [B new]] {}\n return $r\n}\n'+U,
'lassign-name':'proc mk {c} {\n set n r\n set r [A new]\n lassign [list [B new]] $n\n return $r\n}\n'+U,
'lassign-plain':'proc mk {c} {\n set r [A new]\n lassign [list [B new]] r\n return $r\n}\n'+U,
'upvar-name':'proc mk {c} {\n set n r\n set r [A new]\n upvar 0 $n q\n set q [B new]\n return $r\n}\n'+U,
'dictfor':'proc mk {c} {\n set r [A new]\n dict for {k r} [list 1 [B new]] {}\n return $r\n}\n'+U,
'lmap-name':'proc mk {c} {\n set n r\n set r [A new]\n lmap $n [list [B new]] {}\n return $r\n}\n'+U,
'lset':'proc mk {c} {\n set r [A new]\n lset r [B new]\n return $r\n}\n'+U,
'scan':'proc mk {c} {\n set r [A new]\n scan [B new] %s r\n return $r\n}\n'+U,
'regexp':'proc mk {c} {\n set r [A new]\n regexp {.*} [B new] r\n return $r\n}\n'+U,
'again-foreach':'proc mk {c} {A create ::ob}\nset o [mk 1]\nforeach p [list $o] {$p destroy; B create $p}\n$o sum\n',
'again-foreach-in':'proc mk {c} {\n set r [A create ::ob]\n foreach p [list $r] {$p destroy; B create $p}\n return $r\n}\n'+U,
'again-list':'proc mk {c} {A create ::ob}\nset o [mk 1]\nset p [lindex [list $o] 0]\n$p destroy\nB create $p\n$o sum\n',
'again-proc':'proc mk {c} {A create ::ob}\nproc remake {p} {$p destroy; B create $p}\nset o [mk 1]\nremake $o\n$o sum\n',
'again-arr':'proc mk {c} {A create ::ob}\nset o [mk 1]\nset h(k) $o\n$h(k) destroy\nB create $h(k)\n$o sum\n',
'again-name':'proc mk {c} {A create ::ob}\nset o [mk 1]\n::ob destroy\nB create ::ob\n$o sum\n',
'again-class':'proc mk {c} {A create ::ob}\nset o [mk 1]\nforeach p [list $o] {oo::objdefine $p class B}\n$o sum\n',
'swap-helper':'proc mk {c} {A new}\nproc oth {c} {B new}\nproc swap {a b} {rename $b {}; rename $a $b}\nswap oth mk\n'+U,
'import-force':'proc mk {c} {A new}\nnamespace eval nx {proc mk {c} {B new}; namespace export mk}\nnamespace import -force ::nx::mk\n'+U,
'alias-helper':'proc mk {c} {A new}\nproc oth {c} {B new}\nproc al {a b} {interp alias {} $a {} $b}\nal mk oth\n'+U,
'def-helper':'proc mk {c} {A new}\nproc df {n b} {proc $n {c} $b}\ndf mk {B new}\n'+U,
'def-uplevel':'proc mk {c} {A new}\nuplevel #0 {proc mk {c} {B new}}\n'+U,
'def-string':'proc mk {c} {A new}\nset s "proc mk {c} {B new}"\neval $s\n'+U,
'eval-bracket':'proc mk {c s} {\n set z [eval $s]\n A new\n}\nset o [mk 1 {return [B new]}]\n$o sum\n',
'eval-line':'proc mk {c s} {\n eval $s\n A new\n}\nset o [mk 1 {return [B new]}]\n$o sum\n',
'eval-arg':'proc mk {c s} {\n quiet [eval $s]\n A new\n}\nset o [mk 1 {return [B new]}]\n$o sum\n',
'eval-expr':'proc mk {c s} {\n if {[eval $s] eq "x"} {return 1}\n A new\n}\nset o [mk 1 {return [B new]}]\n$o sum\n',
'subst-ret':'proc mk {c s} {\n subst $s\n A new\n}\nset o [mk 1 {[return [B new]]}]\n$o sum\n',
}
for n,t in P.items():
    if t.startswith('proc mk'):
        i=t.index('\n',t.index('\n}\n')+1 if t.startswith('proc mk {c} {\n') or t.startswith('proc mk {c s} {\n') else 0)+1
        add('two-'+n,'--- lib.tcl\n'+C+t[:i]+'--- main.tcl\nsource [file join [file dirname [info script]] lib.tcl]\n'+t[i:],'sum A')
    add('one-'+n,C+t,'sum A')
if __name__=='__main__':main()
