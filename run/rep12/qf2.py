# qf.py SERVER...: every edit the editor offers on the examples of #3702-#3715 and #3735 and on neighbouring forms, applied and run
import sys,os,tempfile,subprocess,re
from concurrent.futures import ThreadPoolExecutor as T
sys.path.insert(0,'/tmp/steward-sets/run/wlsp')
from lsp import *
D=os.path.dirname(os.path.realpath(__file__))
PR={}
t=None
for l in open(os.path.join(D,'qf2.txt'),encoding='utf-8'):
    if l.startswith('=== '):t=l[4:].strip();PR[t]=''
    else:PR[t]+=l
BIN='/tmp/steward-sets/bin/'
def run(src,v):
    f=tempfile.NamedTemporaryFile('w',suffix='.tcl',delete=False,encoding='utf-8');f.write(src);f.close()
    try:p=subprocess.run([BIN+'tclsh'+v]+([] if v<'9' else [])+['-encoding','utf-8',f.name],capture_output=True,text=True,timeout=8);r=p.stdout+('ERR '+p.stderr.split('\n')[0] if p.returncode else '')
    except subprocess.TimeoutExpired:r='TIMEOUT'
    os.unlink(f.name);return r
def sel(x):
    L=x.split('\n');o=0;S=set()
    for i,l in enumerate(L):
        a=o+len(l)-len(l.lstrip());b=o+len(l.rstrip())
        if b>a:
            S.add((a,b))
            if i+1<len(L) and L[i+1].strip():S.add((a,o+len(l)+1+len(L[i+1].rstrip())))
        o+=len(l)+1
    for m in re.finditer(r'\$?[\w:]+|!\([^\n]*?\)|\{[^{}\n]*\}|\[[^\[\]\n]*\]|"[^"\n]*"|[“”]',x):S.add((m.start(),m.end()));S.add((m.start(),m.start()))
    return sorted(S)
def one(a):
    b,k,V=a;x=PR[k];d=os.path.realpath(tempfile.mkdtemp(prefix='steward-qf-'));s=S(b,d);f='a.tcl';y=(f'# tcl-dialect: tcl{V}\n')+x;s.open(f,y);s.settle(f)
    dg=[n['params']['diagnostics'] for n in s.notes if n['method']=='textDocument/publishDiagnostics'];dg=dg[-1] if dg else [];E={};dis={}
    for p,q in sel(y)+[None]*0:
        rg={'start':pos(y,p),'end':pos(y,q)}
        cx=[z for z in dg if off(y,z['range']['start'])<=q and p<=off(y,z['range']['end'])]
        for r in s.rq('textDocument/codeAction',{'textDocument':{'uri':s.u(f)},'range':rg,'context':{'diagnostics':cx}}) or []:
            if not isinstance(r,dict):continue
            if r.get('disabled'):dis[r['title'][:50]]=r['disabled']['reason'];continue
            if 'edit' not in r and 'data' in r:r=s.rq('codeAction/resolve',r)
            if r.get('edit'):
                n=apply({f:y},r['edit'],s)[f]
                if n!=y:E.setdefault(n,r['title'])
    if s.dead:E['']='SERVER DEAD'
    s.close();o=run(y,V);B=[]
    for n,ti in E.items():
        w=run(n,V)
        if w!=o:B.append((ti,o[:60],w[:90],n))
    return b,k,V,len(E),len(dg),B
J=[(b,k,V) for b in sys.argv[1:] for k in PR for V in ('8.6','9.0')];R=list(T(6).map(one,J))
for b in sys.argv[1:]:
    q=[r for r in R if r[0]==b];print('##',b,'programs',len(PR),'edits',sum(r[3] for r in q),'changed result',sum(len(r[5]) for r in q),'in',sorted({r[1] for r in q if r[5]}))
    for r in q:
        if b!='r227':
            for ti,o,w,n in r[5]:print('  ',r[1],r[2],ti,'|',repr(o),'->',repr(w));print('      '+n.replace('\n','\n      ') if '-v' in os.environ.get('Q','') else '',end='')
