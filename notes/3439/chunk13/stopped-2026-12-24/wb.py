import sys,re,datetime
p='/home/user/whiteboard/WHITEBOARD.md'; s=open(p).read()
i=s.index('### 13 Bytecode and codegen parity'); j=s.index('<!-- end 13',i)
sec=s[i:j]; now=datetime.datetime.utcnow().strftime('%Y-%m-%dT%H:%M:%SZ')
state=open(sys.argv[1]).read().strip()
sec=re.sub(r'^- State: .*$',lambda m:'- State: '+state,sec,count=1,flags=re.M)
sec=re.sub(r'^- Last check-in: .*$','- Last check-in: '+now,sec,count=1,flags=re.M)
for a,b in [l.split(' ==> ') for l in open(sys.argv[2]).read().splitlines() if l]:
    assert sec.count(a)==1,(a,sec.count(a)); sec=sec.replace(a,b)
open(p,'w').write(s[:i]+sec+s[j:])
