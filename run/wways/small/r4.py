"""Method renames where a class changes its name, another class takes the old name, or an object changes its class (rule A's tenth commit).
python3 r4.py SERVER 8.6 [regex]   BREAK must be 0; compare 'ok' and 'refused' between builds. PART=i/n, J."""
import sys,itertools;sys.path.insert(0,'/mnt/project-files/release-2.2.8/woren')
import os
from renlib import add,main,NEW,P
NEW[0]=lambda f,w:[('free','zfresh')]
A='oo::class create A {\n method sum {} {puts a}\n method two {} {puts a2}\n}\n'
K='oo::class create K {\n superclass A\n}\n'
KO='oo::class create K {\n superclass A\n method sum {} {puts k; next}\n}\n'
B='oo::class create B {\n method sum {} {puts b}\n}\n'
BK='oo::class create K {\n method sum {} {puts new}\n}\n'
CH={ # how a class or an object changes
 'ren':(K,'rename K S\n',['S']),'ren-own':(KO,'rename K S\n',['S']),
 'ren-again':(K,'rename K S\n'+BK,['S','K']),'ren-again-sub':(K,'rename K S\noo::class create K {superclass S}\n',['S','K']),
 'ren-again-other':(K+B,'rename K S\noo::class create K {superclass B}\n',['S','K']),
 'ren-twice':(K,'rename K S\nrename S T\n',['T']),'ren-back':(K,'rename K S\nrename S K\n',['K']),'ren-swap':(K+B,'rename K S\nrename B K\nrename S B\n',['K','B']),
 'ren-var':(K,'set n S\nrename K $n\n',['S','$n']),'ren-if':(K+B,'if {[llength $argv]==0} {rename K S; rename B K} else {rename B S}\n',['S','K']),
 'ren-del':(K+B,'rename K {}\nrename B K\n',['K']),'ren-proc':(K+B,'proc sw {} {rename K S; rename B K}\nsw\n',['S','K']),'ren-ns':(K,'namespace eval q {}\nrename K ::q::S\n'+BK,['q::S','::q::S','K']),
 'self':(K+B,'oo::objdefine K method make {} {my new}\nrename K S\n',['S'])}
USE={'direct':'[%s new] sum\n','var':'set o [%s new]\n$o sum\n','proc':'proc mk {} {%s new}\n[mk] sum\n','procvar':'proc mk {} {return [%s new]}\nset o [mk]\n$o sum\n','create':'%s create obj\nobj sum\n','param':'proc go {o} {$o sum}\ngo [%s new]\n','meth':'oo::class create F {\n method mk {} {return [%s new]}\n}\n[[F new] mk] sum\n','class':'set o [%s new]\nset c [info object class $o]\n[$c new] sum\n','class1':'set o [%s new]\n[[info object class $o] new] sum\n'}
for (h,(d,c,names)),(u,t) in itertools.product(CH.items(),USE.items()):
    for i,n in enumerate(names):
        x=t%n;add(f'{h}-{u}-{i}',A+d+c+x,'sum')
        if u in('direct','procvar'):add(f'{h}-{u}-{i}-two','--- lib.tcl\n'+A+d+c+'--- main.tcl\nsource [file join [file dirname [info script]] lib.tcl]\n'+x,'sum')
        if u=='var':add(f'{h}-before-{i}',A+d+'set o [%s new]\n'%(d.split('create ')[1].split()[0])+c+'$o sum\n','sum')
OB={'lit':'oo::objdefine $o class B\n','var':'set c B\noo::objdefine $o class $c\n','back':'oo::objdefine $o class B\noo::objdefine $o class A\n','if':'if {[llength $argv]==0} {oo::objdefine $o class B}\n','body':'oo::objdefine $o {\n class B\n}\n','proc':'proc ch {x} {oo::objdefine $x class B}\nch $o\n','self':'oo::objdefine $o method turn {} {oo::objdefine [self] class B}\n$o turn\n','sub':'oo::class create C {superclass A}\noo::objdefine $o class C\n','other':'set p $o\noo::objdefine $p class B\n','mixin':'oo::objdefine $o mixin B\n','eval':'set s [list oo::objdefine $o class B]\neval $s\n','name':'oo::objdefine [set o] class ::B\n'}
AF={'call':'$o sum\n','cls':'[[info object class $o] new] sum\n','clsvar':'set k [info object class $o]\n[$k new] sum\n','isa':'puts [info object isa typeof $o A]\n$o sum\n','copy':'set q [oo::copy $o]\n$q sum\n','both':'$o sum\n[A new] sum\n[B new] sum\n','proc':'proc cl {x} {[[info object class $x] new] sum}\ncl $o\n','new':'proc mk {x} {return [[info object class $x] new]}\n[mk $o] sum\n','clscreate':'[info object class $o] create zz\nzz sum\n','methods':'puts [llength [info class methods [info object class $o]]]\n$o sum\n'}
MK={'new':('','set o [A new]\n'),'mk':('proc mk0 {} {return [A new]}\n','set o [mk0]\n'),'named':('','A create oa\nset o oa\n')}
for (h,c),(u,t),(m,(p,s)) in itertools.product(OB.items(),AF.items(),MK.items()):
    if m=='named' and u in('copy','isa','methods'):continue
    add(f'obj-{h}-{u}-{m}',A+B+p+s+c+t,'sum')
    if h in('lit','proc') and u in('call','new'):add(f'obj-{h}-{u}-{m}-two','--- lib.tcl\n'+A+B+p+'--- main.tcl\nsource [file join [file dirname [info script]] lib.tcl]\n'+s+c+t,'sum')
i,n=map(int,os.environ.get('PART','0/1').split('/'));keep=list(P)[i::n]
for k in list(P):
    if k not in keep:del P[k]
if __name__=='__main__':main()
