"""the programs of forms11.py, each cut in two files behind every line"""
import sys,re;sys.path[:0]=['/mnt/project-files/release-2.2.8/woren','/mnt/project-files/tcloo/pr11']
import renlib;from renlib import add,main,NEW
from formlist import P
NEW[0]=lambda f,w:[('free','zfresh')]
from tcl_parts import commands
for n,(p,_) in P.items():
    if n.startswith('L'): continue
    w=re.match(r'(::)?(\w+)',p[p.index('|')+1:])[2]; c=commands(p.replace('|','',1))
    for k in range(1,len(c)):
        add(f'{n}-{k}','--- lib.tcl\n'+''.join(c[:k])+'--- main.tcl\nsource [file join [file dirname [info script]] lib.tcl]\n'+''.join(c[k:]),w)
main()
