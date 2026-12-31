# python3 five.py r.py BUILD: the rename check of r.py on progs5
import sys
a=sys.argv.pop(1);import progs5,progs
s=open(progs.HERE+'/'+a).read();exec(compile(s.replace('from progs import *','from progs import *;from progs5 import P;W=W+"5";os.makedirs(W,exist_ok=True);os.chdir(W)').replace('steward-wret-w','steward-wret-w5'),a,'exec'))
