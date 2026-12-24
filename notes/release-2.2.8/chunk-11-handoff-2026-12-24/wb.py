"""Edit section 11 only: --set 'Key=value' for header bullets, --log 'text', --q/--a insertion, then commit and push."""
import argparse,re,subprocess,datetime,sys
W='/home/user/whiteboard'
def sh(*a,check=True): return subprocess.run(a,cwd=W,check=check,text=True,capture_output=True)
p=argparse.ArgumentParser();p.add_argument('--set',action='append',default=[]);p.add_argument('--log',action='append',default=[])
p.add_argument('--q',action='append',default=[]);p.add_argument('--a',action='append',default=[]);p.add_argument('--sub',nargs=2,action='append',default=[]);p.add_argument('-m',required=True)
o=p.parse_args()
for n in range(5):
    sh('git','fetch','origin','coord/whiteboard'); sh('git','reset','--hard','origin/coord/whiteboard') if not sh('git','log','origin/coord/whiteboard..HEAD','--oneline').stdout else sys.exit('unpushed local commits')
    f=W+'/WHITEBOARD.md';t=open(f).read()
    s=t.index('### 11 Runtimes');e=t.index('\n### 12 ',s);x=t[s:e]
    now=datetime.datetime.now(datetime.UTC).strftime('%Y-%m-%dT%H:%MZ')
    def setk(x,k,v):
        r=re.compile(r'^- '+re.escape(k)+r':.*$',re.M); assert len(r.findall(x))==1,k
        return r.sub(lambda m:f'- {k}: {v}',x)
    x=setk(x,'Last check-in',now)
    for kv in o.set: k,v=kv.split('=',1); x=setk(x,k,v)
    for a,b in o.sub:
        assert x.count(a)==1,(x.count(a),a); x=x.replace(a,b)
    for q in o.q: x=x.replace('- Questions:\n','- Questions:\n  - '+q.replace('NOW',now)+'\n',1)
    for q in o.a: x=x.replace('- Answers:\n','- Answers:\n  - '+q.replace('NOW',now)+'\n',1)
    for l in o.log: x=x.replace('<!-- end 11:',f'- {now} {l}\n<!-- end 11:',1)
    open(f,'w').write(t[:s]+x+t[e:])
    sh('git','commit','-am','wb 11: '+o.m)
    r=sh('git','push','origin','coord/whiteboard',check=False)
    if r.returncode==0: print(sh('git','show','--stat','--format=%h %s').stdout); break
    print(r.stderr); sh('git','reset','--hard','HEAD~1')
else: sys.exit('push failed')
