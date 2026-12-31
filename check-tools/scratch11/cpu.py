import subprocess,os,sys
from concurrent.futures import ThreadPoolExecutor as T
f=sys.argv[1];J=[a.split(':') for a in sys.argv[2:]]
def g(j):
    p=subprocess.Popen(['prlimit','--cpu=40','/home/user/bin/tcl-'+j[0],j[1],'--dialect','tcl8.6',j[2] if len(j)>2 else f],stdout=-3,stderr=-3);_,s,u=os.wait4(p.pid,0);p.returncode=s;return *j,'end' if not os.WIFSIGNALED(s) else 'KILLED',round(u.ru_utime+u.ru_stime,2)
with T(3) as e:
    for r in e.map(g,J):print(*r)
