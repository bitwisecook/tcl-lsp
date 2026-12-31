# reduce.py PROG LINE KIND NEW [OLD]: keep the fault while removing brace-balanced line blocks
import os;V=os.environ.get('V','8.6');import sys,subprocess,re,os,hashlib
f,ln,kind,new=sys.argv[1:5];old=sys.argv[5] if len(sys.argv)>5 else None
src=open(f).read().split('\n');mark=src[int(ln)-1]
m=re.search(r'\$o (\w+)|\[\w+ spawn\] (\w+)',mark);w=re.search(sys.argv[6],'\n'.join(src)).group(0) if len(sys.argv)>6 else None
tmp='/tmp/r/red4/%d.tcl'%os.getpid()
tag=re.search(r'"(U\d+) bad',mark).group(1)
def diag(b,L):
    o=subprocess.run(['/home/user/bin/tcl-'+b,'diag','--dialect','tcl'+V,tmp],capture_output=True,text=True).stdout
    return any('"%s bad'%tag in L[int(x)-1] for x in re.findall(r'(?m)^\S+?:(\d+):\d+: \w+ +W308',o))
def ok(L):
    t='\n'.join(L)
    if t.count('{')!=t.count('}') : return False
    open(tmp,'w').write(t)
    r=subprocess.run(['tclsh'+V,tmp],capture_output=True,text=True,timeout=10)
    if r.returncode or r.stderr: return False
    R=[x for x in r.stdout.split('\n') if x.startswith(tag+' ')]
    if not R: return False
    works=any(not x.endswith(' bad') for x in R)
    if kind=='FALSE': return works and diag(new,L)
    return not works and diag(old,L) and not diag(new,L)
assert ok(src),'does not reproduce'
L=src;ch=True
while ch:
    ch=False
    for s in (40,25,16,12,9,7,5,4,3,2,1):
        i=0
        while i+s<=len(L):
            N=L[:i]+L[i+s:]
            if ok(N): L=N;ch=True
            else: i+=1
    # unwrap: drop an opening line and its closing one
    for i in range(len(L)):
        if i<len(L) and L[i].rstrip().endswith('{'):
            for j in range(i+1,len(L)):
                if L[j].strip() in('}','} finally {set z 2}'):
                    N=L[:i]+L[i+1:j]+L[j+1:]
                    if ok(N): L=N;ch=True;break
print('##',f,kind,tag);print('\n'.join(L))
