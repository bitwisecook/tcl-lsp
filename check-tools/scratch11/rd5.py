import glob,re,subprocess,os,collections,json
from concurrent.futures import ThreadPoolExecutor
O='/home/user/out/check-c9c6c317/';J=[]
for f in sorted(glob.glob(O+'list-forms-*.txt')):
    s=open(f).read();m=re.match(r'(\S+) (\S+)',s);l=re.search(r'(?m)^vs p7h true LOST (\d+)(.*)$',s)
    W=l[2].split()
    for q in W:J.append((f[-5:-4],m[1],m[2],*q.split(':')))
    if int(l[1])!=len(W):print(f[-6:],'only',len(W),'of',l[1],'listed')
J=[('x','8.6','/tmp/wliste9gc4nqn','l.0065','16'),('y','9.0','/tmp/wlisthlef3y9w','l.0104','17'),('y','9.0','/tmp/wlisthlef3y9w','l.0104','21'),('y','9.0','/tmp/wlisthlef3y9w','l.0104','23'),('z','8.6','/tmp/wlistaq4z6s74','l.0012','17'),('z','8.6','/tmp/wlistaq4z6s74','l.0012','19')]
def warn(b,v,p,ln):
    o=subprocess.run([f'/home/user/bin/tcl-{b}','diag','--enable','W210','--dialect','tcl'+v,p],capture_output=True,text=True).stdout
    return bool(re.search(rf'(?m)^\S+:{ln}:\d+: \w+ +W210 ',o))
def red(j):
    sd,v,d,k,ln=j;L=open(f'{d}/{k}.tcl').read().rstrip('\n').split('\n');n=int(ln)-1;p=f'/tmp/r/rd/{sd}-{k}-{ln}.tcl'
    def ok(L,n):
        t='\n'.join(L)+'\n';open(p,'w').write(t)
        if subprocess.run(['tclsh'+v],input='puts [info complete [read [open {%s}]]]'%p,capture_output=True,text=True).stdout.strip()!='1':return False
        # truth: the read itself fails for both values
        i=n;x=re.search(r'\$([abd])"?\]?"?\}?.*; #(\d+)$',L[i])
        M=[('' if re.search(r'; #\d+$',y) else y) for y in L];M=M[:i]+[f'puts stderr READ[info exists {x[1]}]']+M[i+1:];open(p+'.run','w').write('\n'.join(M))
        tot=0
        for c in '01':
            e=re.findall(r'READ(\d)',subprocess.run(['prlimit','--cpu=5','tclsh'+v,p+'.run',c],capture_output=True,text=True,timeout=30).stderr)
            tot+=len(e)
            if '1' in e:return False
        return tot>0 and warn('p9e',v,p,n+1) and not warn('p9e2',v,p,n+1)
    if not ok(L,n):return j,None,None
    ch=True
    while ch:
        ch=False
        for z in(6,4,3,2,1):
            i=0
            while i+z<=len(L):
                if i<=n<i+z:i+=1;continue
                M=L[:i]+L[i+z:];m=n-z if i<n else n
                if ok(M,m):L,n,ch=M,m,True
                else:i+=1
    ok(L,n);return j,'\n'.join(L),{b:warn(b,v,p,n+1) for b in('v227','p7h','p9c','p9d')}
with ThreadPoolExecutor(4) as e:R=list(e.map(red,J))
json.dump(R,open('/tmp/r/rd5.json','w'));print(len(R))
