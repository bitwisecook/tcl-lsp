import sys;sys.path.insert(0,'/mnt/project-files/release-2.2.8/woren')
from renlib import add,main,NEW
C='oo::class create C {method work {} {puts w}}\n'
S={
'define-body':('proc lib {} {puts lib}\noo::class create C {}\noo::define C method late {} {lib}\n[C new] late\n','lib'),
'define-block':('proc lib {} {puts lib}\noo::class create C {}\noo::define C {method late {} {lib}}\n[C new] late\n','lib'),
'define-ctor':('proc lib {} {puts lib}\noo::class create C {}\noo::define C constructor {} {lib}\nC new\n','lib'),
'define-dtor':('proc lib {} {puts lib}\noo::class create C {}\noo::define C destructor {lib}\n[C new] destroy\n','lib'),
'objdefine-body':('proc lib {} {puts lib}\noo::class create C {}\nC create o\noo::objdefine o method late {} {lib}\no late\n','lib'),
'objdefine-block':('proc lib {} {puts lib}\noo::class create C {}\nC create o\noo::objdefine o {method late {} {lib}}\no late\n','lib'),
'class-body':('proc lib {} {puts lib}\noo::class create C {method late {} {lib}}\n[C new] late\n','lib'),
'self-body':('proc lib {} {puts lib}\noo::class create C {self method late {} {lib}}\nC late\n','lib'),
'copy-new':(C+'set o [oo::copy [C new]]\n$o work\n','work'),
'copy-var':(C+'set p [C new]\nset o [oo::copy $p]\n$o work\n','work'),
'copy-direct':(C+'[oo::copy [C new]] work\n','work'),
'copy-named':(C+'C create a\noo::copy a b\nb work\n','work'),
'copy-class':(C+'oo::copy C D\n[D new] work\n','work'),
'selfclass-eq':('oo::class create C {method m {} {if {[self class] eq "::C"} {puts own}}}\n[C new] m\n','C'),
'selfclass-eq2':('oo::class create C {method m {} {puts own}}\nset o [C new]\nif {[info object class $o] eq "::C"} {puts yes}\n','C'),
'selfclass-sw':('oo::class create C {method m {} {puts own}}\nset o [C new]\nswitch [info object class $o] {::C {puts yes}}\n','C'),
'selfmethod-eq':('oo::class create C {method work {} {if {[self method] eq "work"} {puts own}}}\n[C new] work\n','work'),
'export-late':(C+'set o [C new]\n$o work\noo::define C {unexport work; export work}\n[C new] work\n','work'),
}
for k,(t,w) in S.items():add(k,t,w)
def nn(f,w):
    yield 'free','Zfresh' if w[0].isupper() else 'zfresh'
    if w=='work':yield 'case','Zfresh'
NEW[0]=nn
main()
