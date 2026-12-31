# redw.py FILE LINE NAME: smallest line set in which p10m warns W21x for NAME and v2.2.7 doesn't, input stays complete
import subprocess,sys,re,os,tempfile
T=open(sys.argv[1]).read().split('\n');N=sys.argv[2];d=tempfile.mkdtemp()
ok=lambda L:0
import itertools
i=itertools.count()
def run(b,p):return subprocess.run(['/home/user/bin/tcl-'+b,'diag','--dialect','tcl8.6',p],capture_output=True,text=True).stdout
def hit(L):
    p=f'{d}/t.tcl';s='\n'.join(L);open(p,'w').write(s)
    if s.count('{')!=s.count('}') or s.count('[')!=s.count(']'):return 0
    n=[m for m in re.findall(r"W21[03] +Variable '([^']*)'",run('p10m',p))]
    return N in n and N not in re.findall(r"W21[03] +Variable '([^']*)'",run('p9ek',p))
assert hit(T)
k=len(T)//2
while k:
    j=0;c=0
    while j<len(T):
        U=T[:j]+T[j+k:]
        if hit(U):T=U;c=1
        else:j+=k
    if not(c and k==1):k//=2
print('\n'.join(T))
