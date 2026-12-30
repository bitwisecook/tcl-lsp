import sys;sys.path.insert(0,'/mnt/project-files/release-2.2.8/woren')
from renlib import add,main,NEW
C='oo::class create C {method work {} {puts w}}\noo::class create D {method go {} {puts g}}\n'
for k,t in {
'a':'set o [oo::copy [C new]]\nset o [D new]\nset o [oo::copy [C new]]\n$o work\n',
'b':'set o [D new]\nset o [oo::copy [C new]]\n$o work\n',
'c':'set o [oo::copy [C new]]\n$o work\nset o [D new]\n$o go\n',
'd':'set o [C new]\nset o [oo::copy [C new]]\n$o work\n',
'e':'oo::class create E {method work {} {puts e}}\nset o [oo::copy [C new]]\nset o [E new]\nset o [oo::copy [C new]]\n$o work\n',
'f':'oo::class create E {method work {} {puts e}}\nset o [E new]\n$o work\nset o [oo::copy [C new]]\n$o work\n',
'g':'oo::class create E {method work {} {puts e}}\nset o [E new]\n$o work\nset o [lindex [list [C new]] 0]\n$o work\n',
'h':'oo::class create E {method work {} {puts e}}\nset o [E new]\n$o work\nproc mk {} {C new}\nset o [mk]\n$o work\n',
'i':'oo::class create E {method work {} {puts e}}\nset o [E new]\nset o [eval {C new}]\n$o work\n',
}.items():add('copy-'+k,C+t,'work')
NEW[0]=lambda f,w:[('free','zfresh')]
main()
