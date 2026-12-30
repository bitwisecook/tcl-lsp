import sys,re
a=sys.argv.pop(1);import progs2,progs
progs.P=progs2.P
s=open(progs.HERE+'/'+a).read();exec(compile(s.replace('from progs import *','from progs import *;from progs2 import P;W=W+"2";os.makedirs(W,exist_ok=True);os.chdir(W)'),a,'exec'))
