"""ren1.py SERVER FILE NEEDLE NEWNAME : rename the symbol at the first NEEDLE; prints the edited file"""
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
at=src.index(sys.argv[3])+len(sys.argv[3])-1;pre=src[:at]
r=req(2,'textDocument/rename',{'textDocument':{'uri':u},'position':{'line':pre.count('\n'),'character':len(pre)-pre.rfind('\n')-1},'newName':sys.argv[4]})
print('answer',None if r is None else list(r))
E=[]
for c in (r or {}).get('documentChanges',[]): E+=c['edits']
for c in (r or {}).get('changes',{}).values(): E+=c
L=src.split('\n')
for e in sorted(E,key=lambda e:(-e['range']['start']['line'],-e['range']['start']['character'])):
    a,b=e['range']['start'],e['range']['end'];l=L[a['line']];L[a['line']]=l[:a['character']]+e['newText']+l[b['character']:]
print('\n'.join(L));p.kill()
