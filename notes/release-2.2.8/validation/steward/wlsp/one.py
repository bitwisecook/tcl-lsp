import sys,tempfile;from lsp import *
for b in sys.argv[2:]:
    t=open(sys.argv[1]).read();o=t.index('|');t=t.replace('|','',1);s=S(b,tempfile.mkdtemp(),{'dialect':'tcl8.6'});s.open('a.tcl',t);s.settle('a.tcl',9)
    r=s.rq('textDocument/completion',{'textDocument':{'uri':s.u('a.tcl')},'position':pos(t,o)});it=r.get('items',r) if isinstance(r,dict) else r
    print(b,len(it),[x['label'] for x in it][:8]);s.close()
