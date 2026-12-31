import subprocess,sys
B=sys.argv[1];s=open(sys.argv[2]).read()
def bad(t):
    open('/tmp/r/dd.tcl','w').write(t);r=subprocess.run([B,'diag','--dialect','tcl8.6','/tmp/r/dd.tcl'],capture_output=True,text=True);return 'panicked' in r.stderr
assert bad(s);n=2
while len(s)>1:
    c=max(1,len(s)//n);ok=False
    for i in range(0,len(s),c):
        t=s[:i]+s[i+c:]
        if bad(t):s=t;n=max(n-1,2);ok=True;break
    if not ok:
        if c==1:break
        n=min(n*2,len(s))
print(repr(s));bad(s)
