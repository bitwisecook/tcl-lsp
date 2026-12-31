"""Renamed classes, and calls on the class of an object: python3 nbr.py SERVER 8.6"""
import sys,os;sys.path.insert(0,'/mnt/project-files/release-2.2.8/woren')
from renlib import add,main,NEW
NEW[0]=lambda f,w:[('free','Zfresh' if w[0].isupper() else 'zfresh')]
C='oo::class create A {\n method sum {} {puts a}\n}\noo::class create B {\n method sum {} {puts b}\n}\n'
K='oo::class create A {}\noo::objdefine A method sum {} {puts a}\noo::class create B {}\noo::objdefine B method sum {} {puts b}\n'
# the objects are made by a class with another name
R={'ren':'rename A S\n[S new] sum\n','ren-swap':'rename A S\nrename B A\n[S new] sum\n[A new] sum\n',
'ren-again':'rename A S\noo::class create A {\n method sum {} {puts n}\n}\n[S new] sum\n[A new] sum\n',
'ren-again-if':'rename A S\nif {[llength x]} {oo::class create A {\n method sum {} {puts n}\n}}\n[S new] sum\n[A new] sum\n',
'ren-other':'rename A S\nrename S {}\nrename B S\n[S new] sum\n','ren-twice':'rename A S\nrename S T\nrename B S\n[T new] sum\n[S new] sum\n',
'ren-create':'rename A S\nrename B A\nS create x\nA create y\nx sum\ny sum\n','ren-var':'rename A S\nrename B A\nset o [S new]\nset p [A new]\n$o sum\n$p sum\n',
'ren-if':'if {[llength x]} {rename A S} else {rename B S}\n[S new] sum\n','ren-if2':'if {![llength x]} {rename A S} else {rename B S}\n[S new] sum\n',
'ren-proc':'proc mv {} {rename A S; rename B A}\nmv\n[S new] sum\n[A new] sum\n','ren-dyn':'set n S\nrename B $n\n[S new] sum\n[A new] sum\n',
'alias':'interp alias {} S {} A\n[S new] sum\n','alias-swap':'interp alias {} S {} A\ninterp alias {} S {} B\n[S new] sum\n',
'alias-if':'if {[llength x]} {interp alias {} S {} B} else {interp alias {} S {} A}\n[S new] sum\n',
'alias-proc':'proc mk {w} {B new}\ninterp alias {} S {} mk\n[S new] sum\n','proc-named':'proc S {w} {B new}\n[S new] sum\n',
'copy':'oo::copy A S\noo::define S method sum {} {puts s}\n[S new] sum\n[A new] sum\n','ens':'proc mk {} {B new}\nnamespace eval S {namespace ensemble create -map {new ::mk}}\n[S new] sum\n',
'import':'namespace eval q {namespace export A; oo::class create A {method sum {} {puts q}}}\nrename A {}\nnamespace import q::A\n[A new] sum\n',
'loop':'foreach c {0 1} {\n [A new] sum\n if {!$c} {rename A S; rename B A}\n}\n'}
for n,b in R.items():
    add('one-'+n,C+b,'sum'); add('two-'+n,'--- lib.tcl\n'+C+'--- main.tcl\nsource [file join [file dirname [info script]] lib.tcl]\n'+b,'sum')
# a call on the class of an object
P='[info object class $o] sum\n'
I={'plain':'','change':'oo::objdefine $o class B\n','change-body':'oo::objdefine $o {class B}\n','change-if':'if {[llength x]} {oo::objdefine $o class B}\n',
'change-later':None,'change-var':'set p $o\noo::objdefine $p class B\n','change-list':'foreach p [list $o] {oo::objdefine $p class B}\n','change-help':'proc ch p {oo::objdefine $p class B}\nch $o\n',
'set':'set o [B new]\n','set-if':'if {[llength x]} {set o [B new]}\n','again':'$o destroy\nB create ::ob\n','again-var':'$o destroy\nB create $o\n','computed':'set n o\nset $n [B new]\n'}
for n,b in I.items():
    s='set o [A create ::ob]\n'
    b=s+(P+'oo::objdefine $o class B\n'+P if b is None else b+P)
    add('cls-'+n,K+b,'sum'); add('cls2-'+n,'--- lib.tcl\n'+K+'--- main.tcl\nsource [file join [file dirname [info script]] lib.tcl]\n'+b,'sum')
    add('clsp-'+n,K+'proc go {} {\n'+b+'}\ngo\n','sum'); add('clsm-'+n,K+b.replace(P,'proc mk {o} {info object class $o}\n[mk $o] sum\n'),'sum')
if __name__=='__main__':main()
