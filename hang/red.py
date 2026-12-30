import subprocess,sys,re
from concurrent.futures import ThreadPoolExecutor
F,cmd,D,B=sys.argv[1:5];n=0
def hang(t,N=12,L=2.0):
    global n;n+=1;f=f'/tmp/r/hang/red_{B}.tcl';open(f,'w').write(t)
    def r(_):
        try:subprocess.run(['/home/user/bin/tcl-'+B,cmd,'--dialect','tcl'+D,f],capture_output=True,timeout=L);return 0
        except subprocess.TimeoutExpired:return 1
    with ThreadPoolExecutor(4) as e:
        for k in range(0,N,4):
            if sum(e.map(r,range(4))):return True
    return False
t=open(F).read();assert hang(t)
def pieces(t):
    # units: lines, `; ` commands, whole braced words -> {}
    P=[]
    for m in re.finditer(r'[^\n]*\n',t):P.append((m.start(),m.end(),''))
    for m in re.finditer(r'(?<=[{; \n])[^{};\n]+; ',t):P.append((m.start(),m.end(),''))
    st=[]
    for i,c in enumerate(t):
        if c=='{':st.append(i)
        elif c=='}' and st:
            a=st.pop()
            if i-a>1:P.append((a,i+1,'{}'));P.append((a,i+1,t[a+1:i].strip() if '\n' not in t[a:i] else '{}'))
    P.sort(key=lambda p:p[0]-p[1]);return P
import time;t0=time.time();ch=True
while ch and time.time()-t0<float(sys.argv[5]):
    ch=False
    for a,b,r in pieces(t):
        if time.time()-t0>float(sys.argv[5]):break
        u=t[:a]+r+t[b:]
        if len(u)<len(t) and u.count('{')==u.count('}') and hang(u):t=u;ch=True;break
print(n,'tries');open(f'/tmp/r/hang/small_{B}.tcl','w').write(t);print(t)
