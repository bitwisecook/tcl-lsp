import sys,subprocess,json; sys.path.insert(0,__import__('os').path.dirname(__import__('os').path.abspath(__file__))); b=sys.argv[1]; sys.argv=['x']
__import__('os').makedirs('/tmp/rg',exist_ok=True)
import importlib,os; retgen=importlib.import_module(os.environ.get("SET","retgen")); import renlib
from concurrent.futures import ThreadPoolExecutor
def f(n):
    p=f'/tmp/rg/{n}.tcl'; open(p,'w').write(renlib.P[n][0]['main.tcl'])
    ok=[subprocess.run(['tclsh'+v,p],capture_output=True,text=True) for v in('8.6','9.0')]
    o=subprocess.run([b,'diag',p],capture_output=True,text=True).stdout
    return n,[r.returncode for r in ok],[l.split('W308')[1].strip() for l in o.split('\n') if 'W308' in l], (ok[0].stderr or ok[1].stderr)[:80]
with ThreadPoolExecutor(4) as p:
    for r in p.map(f,renlib.P):
        if any(r[1]): print('BASE',r[0],r[3])
        elif r[2]: print('FALSE W308',r[0],len(r[2]))
