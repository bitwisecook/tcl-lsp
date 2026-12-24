import subprocess,sys
src=open(sys.argv[1]).read().split('\n');A,B=sys.argv[2:4];pat=sys.argv[4]
def n(b,L):
    open('rd.tcl','w').write('\n'.join(L));return subprocess.run(['../../bin/tcl-'+b,'diag','--dialect','tcl8.6','rd.tcl'],capture_output=True,text=True).stdout
def ok(L):
    s='\n'.join(L)
    if s.count('{')!=s.count('}'):return False
    a=n(A,L); return any(pat in l for l in a.split('\n')) and not any(pat in l for l in n(B,L).split('\n')) 
assert ok(src)
k=len(src)//2
while k:
    i=0;ch=False
    while i<len(src):
        t=src[:i]+src[i+k:]
        if ok(t):src=t;ch=True
        else:i+=k
    if not ch or k>1:k//=2
print('\n'.join(src))
