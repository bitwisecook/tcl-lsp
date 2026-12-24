import sys,time,pathlib
src=open(pathlib.Path(__file__).with_name('renp2.py')).read().split('def one(')[0].replace('int(sys.argv[2])','0'); exec(src)
big=''.join(f'proc p{i} {{a b}} {{\n  set x [string length $a]; if {{$x > 1}} {{puts "[string range $b 0 1]"}}\n  eval $a\n}}\n' for i in range(400))
one='set l {'+' set proc rename string puts'*2000+'}; eval $l\n'
for n,t in (('16k lines',big),('one long line',one)):
    t+='set c [string le abc]\n'; c=C(); c.req('initialize',{'processId':None,'rootUri':None,'capabilities':{}}); c.w({'method':'initialized','params':{}})
    s=time.time(); c.w({'method':'textDocument/didOpen','params':{'textDocument':{'uri':'file:///q/a.tcl','languageId':'tcl','version':1,'text':t}}})
    r=c.req('textDocument/completion',{'textDocument':{'uri':'file:///q/a.tcl'},'position':{'line':t.count('\n')-1,'character':16}}); print(n,round(time.time()-s,2),'s'); c.p.kill()
