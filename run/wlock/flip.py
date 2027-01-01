import sys,os,json
D=json.load(open('/tmp/log/diff-tcl-lsp-server-p10f46-604-coserv22.json'));srv=sys.argv[1];here='/home/user/tcl-lsp/run/wlock'
code=open(here+'/storm.py').read().split("for f in F[:N]:OPEN.add(f)")[0]
os.environ.update(FILES='1',END='compare');sys.argv=['x',srv,'1','0'];g={'__file__':here+'/storm.py','__name__':'x'};exec(code,g);s=g['s'];W=g['W'];g['stop'][0]=1;g['PK'].unlink(missing_ok=True);import time
def diag(u):
    r=s.req('textDocument/diagnostic',{'textDocument':{'uri':u}});return sorted((d['code'],d['range']['start']['line'],d['range']['start']['character']) for d in r['result']['items'] if d['code'] in('E100','E002'))
v={}
def opn(u,t):v[u]=1;s.note('textDocument/didOpen',{'textDocument':{'uri':u,'languageId':'tcl','version':1,'text':t}})
def ed(u,t):v[u]+=1;s.note('textDocument/didChange',{'textDocument':{'uri':u,'version':v[u]},'contentChanges':[{'text':t}]})
t=os.environ.get('TXT',D['text']);clean='proc ::coserv::setup {} {\n}\n'

def settle(a,n=10):
    o=[]
    for _ in range(n):
        y=diag(a)
        if not o or y!=o[-1]:o.append(y)
        time.sleep(.5)
    p=[(q['code'],q['range']['start']['line'],q['range']['start']['character']) for q in s.diag.get(a,{}).get('diagnostics',[]) if q['code'] in('E100','E002')]
    return o,'published',p

C=os.environ['CASE'];d=W/'k';d.mkdir();a=(d/'a.tcl').as_uri();b=(d/'b.tcl').as_uri();(d/'a.tcl').write_text(t)
if C!='alone':(d/'b.tcl').write_text('set x 1\n')
opn(a,t);print(C,'| opened',*settle(a,6),flush=True)
if C=='alone':
    for n in range(4):ed(a,t+'# %d\n'%n);print('   own edit',n,*settle(a,5),flush=True)
elif C=='b unrelated':
    opn(b,'set x 1\n');print('   b opened',*settle(a,5),flush=True)
    for n in range(4):ed(b,'set x %d\n'%n);print('   b edited',n,*settle(a,5),flush=True)
elif C=='b new proc':
    opn(b,'set x 1\n');print('   b opened',*settle(a,5),flush=True)
    for n in range(5):ed(b,'proc ::z::p%d {} {}\n'%n);print('   b gets p%d'%n,*settle(a,5),flush=True)
elif C=='a closed and opened':
    for n in range(3):
        s.note('textDocument/didClose',{'textDocument':{'uri':a}});time.sleep(1);opn(a,t);print('   reopened',*settle(a,5),flush=True)
s.p.kill()
