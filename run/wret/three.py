# python3 three.py r.py BUILD: the rename check of r.py on progs3
import sys
a=sys.argv.pop(1);import progs3,progs
s=open(progs.HERE+'/'+a).read();exec(compile(s.replace('from progs import *','from progs import *;from progs3 import P;W=W+"3";os.makedirs(W,exist_ok=True);os.chdir(W)'),a,'exec'))
