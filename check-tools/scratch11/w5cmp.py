import subprocess,sys,os,re
from concurrent.futures import ThreadPoolExecutor as T
sys.path.insert(0,'/tmp/steward/run/wdyn');os.environ.update(SEED='11',N='700');sys.argv=['p','8.6','a','b']
exec(open('/tmp/steward/run/wdyn/p.py').read().split('def one(i)')[0])
d='/tmp/r/w5b';os.makedirs(d,exist_ok=True);F=[]
for k in(377,144,496,448):
    for n,t in(('orig',P[k]),('switch->eval',P[k].replace('switch $c 0 $s 1 $s','eval $s')),('no switch',P[k].replace('switch $c 0 $s 1 $s','set z 9'))):
        f=f'{d}/{k}.{n}.tcl'.replace('>','');open(f,'w').write('set S $argv; set C 1; set D 1\n'+t);F.append(f)
for n,t in(('switch-after','switch $c 0 $s 1 $s\nputs $x\n'),('switch-body','switch $c [list 0 $s 1 $s]\nputs $x\n'),('switch-loop','foreach i {1 2} {puts $x; switch $c 0 $s 1 $s}\n'),('switch-unset','switch $c 0 $s 1 $s; unset -nocomplain x\nputs $x\n'),('switch-before','puts $x\nswitch $c 0 $s 1 $s\n')):
    f=f'{d}/s.{n}.tcl';open(f,'w').write('set s $argv; set c 1\n'+t);F.append(f)
B=['v227','rust','p5h','p6b','p6f','p6z']
r=lambda a:int(bool(re.search("W210.*'x'",subprocess.run(['/home/user/bin/tcl-'+a[0],'diag','--enable','W210','--dialect','tcl8.6',a[1]],capture_output=True,text=True).stdout)))
A=[(b,f) for f in F for b in B]
with T(4) as e:v=dict(zip(A,e.map(r,A)))
for f in F:print(f'{f.split("/")[-1]:26}',' '.join(f'{b}:{v[b,f]}' for b in B))
