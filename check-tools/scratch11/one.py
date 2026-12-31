import subprocess,glob,sys
F=sorted(f for f in glob.glob('/tmp/steward/run/whide/t/9.1.*.tcl'));F=[f for f in F if f>='/tmp/steward/run/whide/t/9.1.h00900.tcl'][:60]
from concurrent.futures import ThreadPoolExecutor
def g(f):
    o=[subprocess.run(['/home/user/bin/tcl-'+b,'opt','--dialect','tcl9.1',f],capture_output=True,text=True,errors='replace') for b in('p5h','p5f')]
    return f,o
with ThreadPoolExecutor(3) as e:
    for f,o in e.map(g,F):
        if (o[0].returncode,o[0].stdout)!=(o[1].returncode,o[1].stdout):
            print(f);print(open(f).read())
            for x in o:print('--',x.returncode);print(x.stdout,x.stderr[:300])
print('n',len(F))
