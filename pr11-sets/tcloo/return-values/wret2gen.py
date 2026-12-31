"""The steward's second set (progs2.py). usage: wret2gen.py SERVER VERS [REGEX]"""
import sys,os,renlib
from renlib import add,main
import oogen; renlib.P.clear()
sys.path.insert(0,os.environ.get('WRET','/tmp/w5/wret/run/wret')); here=os.getcwd(); import progs,progs2; os.chdir(here)
for k,t in progs2.P.items(): add('w.'+k,t,'m a b')
if __name__=='__main__': main()
