import sys,subprocess,json,os,time,threading
b,root,f,wait=sys.argv[1:5]; pos=[tuple(map(int,p.split(':'))) for p in sys.argv[5:]]
p=subprocess.Popen([b],stdin=subprocess.PIPE,stdout=subprocess.PIPE,stderr=subprocess.DEVNULL,cwd=root)
got={}
def rd():
    while True:
        n=0
        while True:
            l=p.stdout.readline()
            if not l: return
            l=l.strip()
            if not l: break
            if l.lower().startswith(b'content-length'): n=int(l.split(b':')[1])
        m=json.loads(p.stdout.read(n))
        if 'method' in m and 'id' in m: send({'id':m['id'],'result':[{}] if m['method']=='workspace/configuration' else None})
        elif 'id' in m: got[m['id']]=m
def send(m):
    d=json.dumps({'jsonrpc':'2.0',**m}).encode(); p.stdin.write(b'Content-Length: %d\r\n\r\n'%len(d)+d); p.stdin.flush()
threading.Thread(target=rd,daemon=True).start()
u='file://'+root; send({'id':1,'method':'initialize','params':{'processId':None,'rootUri':u,'workspaceFolders':[{'uri':u,'name':'w'}],'capabilities':{}}})
while 1 not in got: time.sleep(.05)
send({'method':'initialized','params':{}}); send({'method':'textDocument/didOpen','params':{'textDocument':{'uri':u+'/'+f,'languageId':'tcl','version':1,'text':open(root+'/'+f).read()}}})
time.sleep(float(wait))
for i,(l,c) in enumerate(pos,10):
    send({'id':i,'method':'textDocument/hover','params':{'textDocument':{'uri':u+'/'+f},'position':{'line':l,'character':c}}})
    t=time.time()
    while i not in got and time.time()-t<20: time.sleep(.05)
    r=got.get(i,{}).get('result'); print(f'{l}:{c}',repr(r and r['contents'].get('value')))
p.kill()
