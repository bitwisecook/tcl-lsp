import sys;sys.path.insert(0,'/mnt/project-files/release-2.2.8/woren')
from renlib import add,main,NEW
NEW[0]=lambda f,w:[('free','zfresh')]
AB='oo::class create A {method sum {} {return a}}\noo::class create B {method sum {} {return b}}\n'
P={'c3':'set o [A new]; set c B\noo::objdefine $o class $c\nputs [$o sum]\n',
'c3eval':'set o [A new]; set c B\neval [list oo::objdefine $o class $c]\nputs [$o sum]\n',
'c3evals':'set o [A new]; set c B\neval "oo::objdefine $o class $c"\nputs [$o sum]\n',
'c3bracket':'set c B\noo::objdefine [set o [A new]] class $c\nputs [$o sum]\n',
'c3bracket2':'set o [A new]\noo::objdefine [set o] class B\nputs [$o sum]\n',
'c3meth':'oo::define A method turn {c} {oo::objdefine [self] class $c}\nset o [A new]\n$o turn B\nputs [$o sum]\n',
'c4':'set o [A create ::ob]; $o destroy; B create $o\nputs [catch {[info object class $o] sum} m]\n',
'c4new':'set o [A create ::ob]; $o destroy; B create $o\nputs [[[info object class $o] new] sum]\n',
'c5':'set x 1\nif {$x} {interp alias {} S {} B} else {interp alias {} S {} A}\nputs [[S new] sum]\n',
'c5imp':'namespace eval q {oo::class create K {method sum {} {return q}}; namespace export K}\noo::class create K {method sum {} {return k}}\nrename K {}\nnamespace import q::K\nputs [[K new] sum]\n',
'c5imp2':'oo::class create K {method sum {} {return k}}\nnamespace eval q {oo::class create K {method sum {} {return q}}; namespace export K}\nK destroy\nnamespace import q::K\nset o [K new]\nputs [$o sum]\n'}
for n,p in P.items(): add(n,AB+p,'sum')
add('c4self','oo::class create A {self method sum {} {return a}}\noo::class create B {self method sum {} {return b}}\nset o [A create ::ob]; $o destroy; B create $o\nputs [[info object class $o] sum]\n','sum')
main()
