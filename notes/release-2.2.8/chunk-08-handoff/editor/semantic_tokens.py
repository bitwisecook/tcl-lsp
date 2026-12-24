"""sem.py SERVER FILE : semantic tokens of FILE, decoded, one per line"""
import subprocess,sys,json
p=subprocess.Popen([sys.argv[1]],stdin=subprocess.PIPE,stdout=subprocess.PIPE,stderr=subprocess.DEVNULL)
def send(m):
    b=json.dumps({'jsonrpc':'2.0',**m}).encode();p.stdin.write(b'Content-Length: %d\r\n\r\n'%len(b)+b);p.stdin.flush()
def recv():
    n=0
    while (l:=p.stdout.readline().strip()):
        if l.lower().startswith(b'content-length'): n=int(l.split(b':')[1])
    return json.loads(p.stdout.read(n))
def req(i,m,a):
    send({'id':i,'method':m,'params':a})
    while True:
        r=recv()
        if 'method' in r and 'id' in r: send({'id':r['id'],'result':[None]*len(r.get('params',{}).get('items',[])) if r['method']=='workspace/configuration' else None})
        elif r.get('id')==i: return r.get('result')
src=open(sys.argv[2]).read();u='file:///tmp/x.tcl'
c=req(1,'initialize',{'processId':None,'rootUri':None,'capabilities':{'textDocument':{'semanticTokens':{'requests':{'full':True},'tokenTypes':[],'tokenModifiers':[],'formats':['relative']}}}})
send({'method':'initialized','params':{}})
send({'method':'textDocument/didOpen','params':{'textDocument':{'uri':u,'languageId':'tcl','version':1,'text':src}}})
L=c['capabilities']['semanticTokensProvider']['legend']['tokenTypes']
d=req(2,'textDocument/semanticTokens/full',{'textDocument':{'uri':u}})['data'];ln=ch=0;S=src.split('\n')
for i in range(0,len(d),5):
    a,b,n,t,m=d[i:i+5];ln+=a;ch=b if a else ch+b;print(ln+1,ch,repr(S[ln][ch:ch+n]),L[t],m)
p.kill()
