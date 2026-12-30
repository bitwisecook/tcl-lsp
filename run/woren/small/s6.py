"""A procedure defined twice: python3 small/s6.py SERVER 8.6"""
import sys,os;sys.path.insert(0,os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
from renlib import add,main,NEW
NEW[0]=lambda f,w:[('free','zfresh')]
A='oo::class create A {\n method go {} {puts a}\n method sum {} {puts s}\n}\n';B='oo::class create B {\n method go {} {puts b}\n}\n'
add('twice',A+B+'proc cb {o} {$o go}\ncb [B new]\nproc cb {o} {$o sum}\ncb [A new]\n','go sum')
add('twice-if',A+B+'if {[info exists ::env(X)]} {\n proc cb {o} {$o sum}\n} else {\n proc cb {o} {$o go}\n}\ncb [B new]\n','go sum')
add('twice-same',A+B+'proc cb {o} {$o go}\ncb [B new]\nproc cb {o} {$o go}\ncb [A new]\n','go')
add('renamed',A+B+'proc cb {o} {$o go}\nrename cb cc\nproc cb {o} {$o sum}\ncb [A new]\ncc [B new]\n','go sum')
add('namespaces',A+B+'namespace eval n {proc cb {o} {$o go}}\nproc cb {o} {$o sum}\ncb [A new]\nn::cb [B new]\n','go sum')
add('files','--- lib.tcl\n'+A+B+'proc cb {o} {$o go}\ncb [B new]\n--- main.tcl\nsource [file join [file dirname [info script]] lib.tcl]\nproc cb {o} {$o sum}\ncb [A new]\n','go sum')
add('once',A+B+'proc cb {o} {$o go}\ncb [B new]\n','go')
add('two-calls',A+B+'proc cb {o} {$o go}\ncb [B new]\ncb [A new]\n','go')
add('return',A+B+'proc mk {} {return [B new]}\nset o [mk]\n$o go\nproc mk {} {return [A new]}\nset p [mk]\n$p sum\n','go sum')
add('method',A+B+'oo::class create C {\n method f {o} {$o go}\n}\n[C new] f [B new]\noo::define C method f {o} {$o sum}\n[C new] f [A new]\n','go sum')
AB='oo::class create A {\n method go {} {puts a}\n method sum {} {puts s}\n}\noo::class create B {\n method go {} {puts b}\n method sum {} {puts t}\n}\n'
add('both',AB+'proc cb {o} {$o go}\ncb [B new]\nproc cb {o} {$o sum}\ncb [A new]\n','go sum')
add('both-args',AB+'proc cb {o args} {$o go}\ncb [B new] 1\nproc cb {o args} {$o sum}\ncb [A new] 1\n','go sum')
add('args-once',AB+'proc cb {o args} {$o go}\ncb [B new] 1\n','go sum')
add('args-two',AB+'proc cb {o args} {$o go}\ncb [B new] 1\ncb [A new] 1\n','go sum')
add('other-args',AB+'proc cb {o args} {$o go}\ncb [B new] 1\nset o [A new]\n$o go\n','go sum')
add('run',AB+'proc run {o m} {$o $m}\nproc cb {o args} {$o go}\ncb [B new] 1\nproc cb {o args} {$o sum}\ncb [A new] 1\nrun [B new] sum\n','go sum')
A2='oo::class create A {\n method sum {} {puts s}\n}\n'
add('global',A2+B+'proc cb {o} {$o go}\ncb [B new]\nset o [A new]\nproc cb {o} {$o sum}\ncb [A new]\n','go sum')
add('global-nowrite',A2+B+'proc cb {o} {$o go}\ncb [B new]\nproc cb {o} {$o sum}\ncb [A new]\n','go sum')
add('global-once',A2+B+'proc cb {o} {$o go}\nset o [A new]\ncb [B new]\n','go sum')
add('global-both',AB+'proc cb {o} {$o go}\ncb [B new]\nset o [A new]\nproc cb {o} {$o sum}\ncb [A new]\n','go sum')
if __name__=='__main__':main()
