# ws.py DIR MAX BUILD...: open DIR as one workspace; rename up to MAX procs / methods / namespaces variables in it; and again with the file alone
import sys,os,re,glob,time,random,collections,json
D,MX=sys.argv[1].rstrip('/'),int(sys.argv[2]);B=sys.argv[3:]
sys.path[:0]=['/tmp/steward-sets/run/wlsp'];import lsp
fs=sorted(os.path.relpath(p,D) for p in glob.glob(D+'/**/*',recursive=True) if os.path.isfile(p) and p.endswith(('.tcl','.tm','.test')))
T={}
for q in fs:
    try:T[q]=open(f'{D}/{q}',encoding='utf-8').read()
    except Exception:pass
S=[]
for q,t in T.items():
    for m in re.finditer(r'^[ \t]*(proc|method|classmethod)[ \t]+((?:::)?[\w:]*?)(\w+)[ \t]+[\{\w]',t,re.M):S.append((q,m.start(3),m[1],m[3]))
random.seed(5);random.shuffle(S);S=sorted(S[:MX]);print(D,'files',len(T),'places',len(S),flush=True)
R={}
for b in B:
    s=lsp.S(b,D);t0=time.time();first=S[0][0];s.open(first,T[first]);s.settle(first);time.sleep(8);op={first};R[b]={}
    for q,at,k,n in S:
        if q not in op:s.open(q,T[q]);s.settle(q);op.add(q)
        try:e=s.rq('textDocument/rename',{'textDocument':{'uri':s.u(q)},'position':lsp.pos(T[q],at),'newName':n+'Zq'})
        except Exception as x:e={'error':'EXC '+str(x)[:80]}
        R[b][q,at,k,n]=('ref '+str(e['error']) if 'error' in e else 'ok') if e else 'null'
    s.close();print(b,round(time.time()-t0),'s',collections.Counter((k[2],v[:3]) for k,v in R[b].items()),flush=True)
a,*rest=B
for b in rest:
    x=[k for k in R[a] if R[a][k][:3]=='ref' and R[b][k][:3]=='ok'];print(f'{a} refuses, {b} renames:',len(x))
    c=collections.Counter(re.sub(r'`[^`]*`','`x`',re.sub(r'\([^()]*line \d+\)','(F)',R[a][k]))[:170] for k in x)
    for m,n in c.most_common(14):print('   ',n,m)
    f=collections.Counter((re.findall(r'\(([^()]*?), line',R[a][k]) or ['?'])[-1]!=os.path.basename(k[0]) and (re.findall(r'\(([^()]*?), line',R[a][k]) or ['?'])[-1]!=k[0] for k in x);print('    named place in another file:',f)
    for k in x[:12]:print('   e.g.',k[0],k[3],R[a][k][-130:])
if os.environ.get('OUT'):
    with open(os.environ['OUT'],'w') as o:
        o.write('\t'.join(['file','line','col','kind','name']+B)+'\n')
        for k in S:
            q,at,kd,n=k;l=T[q].count('\n',0,at);o.write('\t'.join([q,str(l+1),str(at-(T[q].rfind('\n',0,at)+1)),kd,n]+[R[b][k] for b in B])+'\n')
