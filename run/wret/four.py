# python3 four.py r.py BUILD: the rename check of r.py on progs4
import sys
a=sys.argv.pop(1);import progs4,progs
s=open(progs.HERE+'/'+a).read();exec(compile(s.replace('from progs import *','from progs import *;from progs4 import P;W=W+"4";os.makedirs(W,exist_ok=True);os.chdir(W)').replace('steward-wret-w','steward-wret-w4').replace("in 'AB'","in 'A'"),a,'exec'))
