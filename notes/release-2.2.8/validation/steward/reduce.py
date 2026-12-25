# dd.py file good bad CODE text [first last]: smallest set of lines where `bad` gives CODE with text and `good` doesn't (braces kept balanced)
import subprocess,sys
f,g,b,code,txt=sys.argv[1:6];L=open(f,errors='replace').read().split('\n')
if len(sys.argv)>6:L=L[int(sys.argv[6])-1:int(sys.argv[7])]
def has(x,s):
    open('/tmp/steward-dd.tcl','w').write(s);o=subprocess.run(['../../bin/tcl-'+x,'diag','--dialect','tcl8.6','--enable','W123','/tmp/steward-dd.tcl'],capture_output=True,text=True,timeout=60).stdout
    return any(' '+code+' ' in l and txt in l for l in o.split('\n'))
ok=lambda K:(lambda s:s.count('{')==s.count('}') and s.count('[')==s.count(']') and has(b,s) and not has(g,s))('\n'.join(K)+'\n')
assert ok(L),'does not show'
n=len(L)//2
while n:
    i=0
    while i<len(L):
        K=L[:i]+L[i+n:]
        if K and ok(K):L=K
        else:i+=1 if n<4 else n
    n//=2
# pairs of brace lines
c=True
while c:
    c=False
    for i in range(len(L)):
        for j in range(i+1,len(L)):
            K=L[:i]+L[i+1:j]+L[j+1:]
            if K and ok(K):L=K;c=True;break
        if c:break
print('\n'.join(L))
