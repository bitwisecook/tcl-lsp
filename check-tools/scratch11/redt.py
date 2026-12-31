import subprocess,re,sys
f,ln=sys.argv[1],int(sys.argv[2]);p='/tmp/r/t5/red.tcl'
def w(b,n):return bool(re.search(rf'red\.tcl:{n}:\d+: \w+ +T10\d',subprocess.run([f'/home/user/bin/tcl-{b}','diag','--dialect','tcl8.6',p],capture_output=True,text=True).stdout))
L=open(f).read().rstrip('\n').split('\n');n=ln-1
def bal(L):return subprocess.run(['tclsh8.6'],input='puts [info complete [read [open %s]]]'%p,capture_output=True,text=True).stdout.strip()=='1'
def ok(L,n):
    open(p,'w').write('\n'.join(L)+'\n');return bal(L) and w('p9e',n+1) and not w('p10j',n+1)
print(ok(L,n));ch=True
while ch:
    ch=False
    for z in(8,4,3,2,1):
        i=0
        while i+z<=len(L):
            if i<=n<i+z:i+=1;continue
            M=L[:i]+L[i+z:];m=n-z if i<n else n
            if ok(M,m):L,n,ch=M,m,True
            else:i+=1
print('\n'.join(L))
