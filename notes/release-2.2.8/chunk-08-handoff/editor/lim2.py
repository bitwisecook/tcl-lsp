import sys, pathlib
S='/tmp/claude-0/s/409314351984/scratchpad/p/'; src=open(S+'comp.py').read()
i=src.index('CASES'); i=src.index('[',i); j=src.index('\n]\n',i)
new=r"""[
 ('coroutine-shadow','','proc g {} {yield; while 1 {yield x}}\nnamespace eval q {coroutine string ::g; puts [string le| abc]}\n',0),
 ('interp-shadow','','namespace eval r {interp create string; puts [string le| abc]}\n',0),
 ('coroutine-global','','proc g {} {yield; while 1 {yield x}}\ncoroutine string g\nputs [string le| abc]\n',0),
 ('coroutine-other','','proc g {} {yield; while 1 {yield x}}\ncoroutine c g\nputs [string le| abc]\n',1),
 ('interp-other','','interp create c\nputs [string le| abc]\n',1),
 ('computed-rebind','','proc p {r} {$r string s2}\nputs [string le| abc]\n',1),
"""
open(S+'comp_lim.py','w').write(src[:i]+new+src[j+1:])
