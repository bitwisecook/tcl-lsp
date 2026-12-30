# python3 p.py BUILD: false W308 (every program runs in tclsh 8.6)
from progs import *
def r(f,v='8.6'):
    p=subprocess.run([B+'tclsh'+v,f],capture_output=True,text=True,timeout=20);return p.stdout,p.returncode
b=sys.argv[1]
bad=[];skip=[]
for k,t in P.items():
    f=k+'.tcl';open(f,'w').write(t);o=r(f)
    if o[1]:skip.append(k);continue
    d=subprocess.run([B+'tcl-'+b,'diag',f],capture_output=True,text=True).stdout
    w=[l for l in d.split('\n') if 'W308' in l]
    if w:bad.append((k,w[0][:120]))
print(b,len(P),'programs, not runnable',skip,'\nfalse W308',len(bad));[print('  ',*x) for x in bad]
