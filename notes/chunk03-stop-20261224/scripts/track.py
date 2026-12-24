import json,sys
R='/home/user/audit/'
def load(n):
    t=open(R+n).read(); d=json.loads(t)
    for a in(False,True):
        for e in('\n',''):
            if json.dumps(d,indent=2,ensure_ascii=a)+e==t: return d,a,e
    raise SystemExit(n+' round trip')
def save(n,d,a,e): open(R+n,'w').write(json.dumps(d,indent=2,ensure_ascii=a)+e)
def record(n,key,title,status,ev):
    s,a,e=load('status.json'); s[str(n)]={'status':status,'owner':'2.2.8 chunk 03','note':ev}; save('status.json',s,a,e)
    f,a,e=load('findings.json')
    row=next((x for x in f if x.get('github_issue')==n),None)
    if row is None: row={'key':key,'github_issue':n}; f.append(row)
    row.update(status=status,title=title,evidence=ev); save('findings.json',f,a,e)
