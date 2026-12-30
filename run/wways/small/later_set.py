"""A variable holds a value of unknown class, and a later line gives it an object of A: python3 later_set.py SERVER 8.6"""
import sys,os;sys.path.insert(0,os.path.join(os.path.dirname(os.path.abspath(__file__)),'..','..','woren'))
from renlib import add,main,NEW
NEW[0]=lambda f,w:[('free','zfresh')]
C='oo::class create A {\n method sum {} {puts a}\n}\noo::class create B {\n method sum {} {puts b}\n}\n'
G={'list':('','[lindex [list [B new]] 0]'),'dict':('','[dict get [dict create k [B new]] k]'),'last-value':('oo::class create F {method mk {c} {set v [B new]}}\nset f [F new]\n','[$f mk 1]'),'array':('set h(k) [B new]\n','$h(k)'),'proc-list':('proc mk {} {list [B new]}\n','[lindex [mk] 0]'),'name':('set k B\n','[$k new]'),'upvar':('proc mk {} {upvar 1 o o; set o [B new]; return $o}\n','[mk]')}
for n,(p,v) in G.items():
    add('line-'+n,C+p+f'set o {v}\n$o sum\nset o [A new]\n$o sum\n','sum')
    add('loop-'+n,C+p+f'foreach c {{0 1}} {{\n set o {v}\n $o sum\n set o [A new]\n $o sum\n}}\n','sum')
    add('proc-'+n,C+p+f'proc go {{}} {{\n foreach n [info globals] {{if {{$n in {{f h k}}}} {{global $n}}}}\n set o {v}\n $o sum\n set o [A new]\n $o sum\n}}\ngo\n','sum')
if __name__=='__main__':main()
