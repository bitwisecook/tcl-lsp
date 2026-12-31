"""The steward's set run/wret under this runner. usage: wretgen.py SERVER VERS [REGEX]"""
import sys,os,renlib
from renlib import add,main
import oogen; renlib.P.clear()
sys.path.insert(0,'/tmp/w5/wret/run/wret'); here=os.getcwd(); import progs; os.chdir(here)
for k,t in progs.P.items(): add('w.'+k,t,'m a b')
if __name__=='__main__': main()
