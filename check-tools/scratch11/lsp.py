import subprocess,json,sys
p=subprocess.Popen([sys.argv[1]],stdin=subprocess.PIPE,stdout=subprocess.PIPE,stderr=subprocess.PIPE)
def s(m):
    b=json.dumps(m).encode();p.stdin.write(b'Content-Length: %d\r\n\r\n'%len(b)+b);p.stdin.flush()
def rd():
    n=0
    while True:
        l=p.stdout.readline()
        if not l:return None
        l=l.strip()
        if not l:break
        if l.lower().startswith(b'content-length'):n=int(l.split(b':')[1])
    return json.loads(p.stdout.read(n))
t=open('/tmp/r/dd.tcl').read()
s({'jsonrpc':'2.0','id':1,'method':'initialize','params':{'processId':None,'rootUri':None,'capabilities':{}}})
while (m:=rd()) and m.get('id')!=1:pass
s({'jsonrpc':'2.0','method':'initialized','params':{}});s({'jsonrpc':'2.0','method':'textDocument/didOpen','params':{'textDocument':{'uri':'file:///tmp/a.tcl','languageId':'tcl','version':1,'text':t}}})
s({'jsonrpc':'2.0','id':2,'method':'textDocument/documentSymbol','params':{'textDocument':{'uri':'file:///tmp/a.tcl'}}});s({'jsonrpc':'2.0','id':3,'method':'textDocument/semanticTokens/full','params':{'textDocument':{'uri':'file:///tmp/a.tcl'}}})
import threading,time;threading.Timer(12,p.kill).start()
while (m:=rd()):print(str(m)[:200])
print('end',p.wait(),p.stderr.read()[-400:].decode())
