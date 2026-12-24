"""comp.py SERVER : completion labels at each '|' in the case list; '-' if none."""
import subprocess,json,sys,threading,queue
CASES=[l.encode().decode('unicode_escape') for l in open(sys.argv[2]).read().splitlines() if l]
p=subprocess.Popen([sys.argv[1]],stdin=subprocess.PIPE,stdout=subprocess.PIPE,stderr=subprocess.DEVNULL)
q=queue.Queue()
def rd():
    while True:
        n=0
        while True:
            l=p.stdout.readline()
            if not l: return
            if l==b'\r\n': break
            if l.lower().startswith(b'content-length'): n=int(l.split(b':')[1])
        m=json.loads(p.stdout.read(n))
        if 'method' in m and 'id' in m: snd({'jsonrpc':'2.0','id':m['id'],'result':[{}]*len(m['params'].get('items',[])) if m['method']=='workspace/configuration' else None})
        else: q.put(m)
def snd(m):
    b=json.dumps(m).encode(); p.stdin.write(b'Content-Length: %d\r\n\r\n'%len(b)+b); p.stdin.flush()
threading.Thread(target=rd,daemon=True).start()
i=[0]
def req(me,pa):
    i[0]+=1; snd({'jsonrpc':'2.0','id':i[0],'method':me,'params':pa})
    while True:
        m=q.get(timeout=60)
        if m.get('id')==i[0]: return m.get('result')
req('initialize',{'processId':None,'rootUri':None,'capabilities':{}}); snd({'jsonrpc':'2.0','method':'initialized','params':{}})
for n,c in enumerate(CASES):
    at=c.index('|'); t=c[:at]+c[at+1:]; pre=c[:at]; u=f'untitled:c{n}.tcl'
    snd({'jsonrpc':'2.0','method':'textDocument/didOpen','params':{'textDocument':{'uri':u,'languageId':'tcl','version':1,'text':t}}})
    r=req('textDocument/completion',{'textDocument':{'uri':u},'position':{'line':pre.count('\n'),'character':len(pre)-pre.rfind('\n')-1}})
    items=r if isinstance(r,list) else (r or {}).get('items',[])
    L=[x['label'] for x in items]
    print('Y' if 'length' in L[:3] and len(L)<12 else 'N',len(L),repr(c))
p.kill()
