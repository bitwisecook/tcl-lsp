import os,sys; sys.path.insert(0,os.path.dirname(os.path.abspath(__file__)))
from lsp import S
t='''oo::class create C {
    constr {} {
        puts made
    }
    meth speak {} {
        puts $undefined
    }
}
[C new] speak
'''
full=t.replace('constr ','constructor ').replace('meth ','method ')
q=t.replace('constr ','::oo::define::constructor ').replace('meth ','::oo::define::method ')
for b in sys.argv[1:]:
  for n,x in(('short',t),('qualified',q),('full',full)):
    s=S(b,{'a.tcl':x}); r=s.req('textDocument/semanticTokens/full','a.tcl'); d=(r or {}).get('data',[]); l=c=0; o=[]
    for i in range(0,len(d),5):
        l+=d[i]; c=d[i+1] if d[i] else c+d[i+1]
        w=x.split('\n')[l][c:c+d[i+2]]
        if 'const' in w or 'meth' in w: o.append((w,d[i+3]))
    f=s.req('textDocument/foldingRange','a.tcl'); print(n,'tokens',o,'folds',sorted((z['startLine']+1,z['endLine']+1) for z in f or [])); s.close()
