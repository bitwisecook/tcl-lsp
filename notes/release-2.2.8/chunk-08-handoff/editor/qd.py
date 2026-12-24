"""usage: q.py SERVER; asks for completion after 'string le' in each source"""
import sys, runpy, json, pathlib
m=runpy.run_path(str(pathlib.Path(__file__).with_name('renp2.py')),run_name='x') if False else None
import subprocess, threading, queue
src=open(pathlib.Path(__file__).with_name('renp2.py')).read().split('def one(')[0].replace('int(sys.argv[2])','0'); exec(src.replace('stderr=subprocess.DEVNULL','stderr=None'))
c=C(); c.req('initialize',{'processId':None,'rootUri':None,'capabilities':{}}); c.w({'method':'initialized','params':{}})
import time
for n,s in enumerate(json.load(sys.stdin)):
    u=f'file:///q/{n}.tcl'; c.w({'method':'textDocument/didOpen','params':{'textDocument':{'uri':u,'languageId':'tcl','version':1,'text':s}}}); time.sleep(.4)
    at=s.index('string le')+9; l=s.count('\n',0,at); col=at-s.rfind('\n',0,at)-1
    r=c.req('textDocument/completion',{'textDocument':{'uri':u},'position':{'line':l,'character':col}})['result']; it=r if isinstance(r,list) else (r or {}).get('items',[])
    print('offers ' if any(i['label']=='length' for i in it) else 'nothing', repr(s))
c.p.kill()
