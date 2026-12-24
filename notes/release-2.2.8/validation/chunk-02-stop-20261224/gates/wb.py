"""Edit only section 02. usage: wb.py 'commit msg' field=value ... ; fields: State, Synced, Claimed, Owner, branch+ , touch+ , note+ , q+ , a+ , merged+"""
import sys,re,subprocess,datetime,pathlib
R=pathlib.Path('/home/user/whiteboard'); f=R/'WHITEBOARD.md'
sh=lambda *a:subprocess.run(a,cwd=R,check=True,capture_output=True,text=True)
sh('git','pull','-q','--rebase','origin','coord/whiteboard')
L=f.read_text().split('\n')
s=next(i for i,l in enumerate(L) if l.startswith('### 02 ')); e=next(i for i in range(s+1,len(L)) if L[i].startswith('### '))
S=L[s:e]
now=datetime.datetime.now(datetime.timezone.utc).strftime('%Y-%m-%dT%H:%MZ')
P={'State':'- State:','Synced':'- Synced to rust at:','Claimed':'- Claimed:','Owner':'- Owner:','Checkin':'- Last check-in:'}
H={'branch':'- Branches & PRs:','merged':'- Merged & replayed:','note':'- Notes / handoff:','q':'- Questions:','a':'- Answers:'}
def idx(p): return next(i for i,l in enumerate(S) if l.startswith(p))
for a in sys.argv[2:]+['Checkin='+now]:
    k,v=a.split('=',1); v=v.replace('{now}',now)
    if k in P: S[idx(P[k])]=P[k]+' '+v
    elif k=='touch+': i=idx('- Touching:'); S[i]='- Touching: '+v+' '+S[i][len('- Touching: '):]
    else: S.insert(idx(H[k[:-1]])+1,'  - '+v)
L[s:e]=S; f.write_text('\n'.join(L))
print(sh('git','diff','--stat').stdout)
sh('git','commit','-qam','wb 02: '+sys.argv[1])
for _ in range(4):
    r=subprocess.run(['git','push','-q','origin','coord/whiteboard'],cwd=R,capture_output=True,text=True)
    if r.returncode==0: print('pushed',now); break
    sh('git','pull','-q','--rebase','origin','coord/whiteboard')
else: print('FAILED',r.stderr)
