"""forms11.py SERVER 8.6[,9.0]: the seven rename forms of #3617 and forms near them, every word renamed at every place"""
import sys,re;sys.path[:0]=['/mnt/project-files/release-2.2.8/woren','/mnt/project-files/tcloo/pr11']
import renlib;from renlib import add,main,NEW
from formlist import P
NEW[0]=lambda f,w:[('free','zfresh')]
for n,(p,_) in P.items():
    w=re.match(r'(::)?(\w+)',p[p.index('|')+1:])[2]
    if not n.startswith('L'): add(n,p.replace('|','',1),w)
main()
