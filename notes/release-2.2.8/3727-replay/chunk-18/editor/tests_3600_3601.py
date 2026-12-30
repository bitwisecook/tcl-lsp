import sys; import os; sys.path.insert(0,os.path.dirname(os.path.abspath(__file__)))
from lsp import S
I='package require tcltest\nnamespace import ::tcltest::*\n'
A=I+'proc near {e a} {return 1}\ncustomMatch close near\ntest a-1 {} -bo\n'
B=I+'proc helper {x} {return $x}\ntest a-1 {} {\n    -body {helper 1}\n    -result 1\n}\n'
for b in sys.argv[1:]:
    s=S(b,{'a.test':A,'b.test':B}); pass
    r=s.req('textDocument/completion','a.test',s.pos('a.test','-bo',3)); it=(r or {}).get('items',r) if isinstance(r,dict) else r; print(' completion',len(it or []),[i['label'] for i in (it or [])][:5])
    r=s.req('textDocument/signatureHelp','a.test',s.pos('a.test','close',2)); print(' signature',[x['label'] for x in (r or {}).get('signatures',[])])
    r=s.req('textDocument/references','a.test',s.pos('a.test','near',1),context={'includeDeclaration':True}); print(' references',[x['range']['start']['line']+1 for x in r or []])
    print(' rename',(s.rename('a.test',s.pos('a.test','near',1))[1] or {}).get('a.test','').split('\n')[2:4])
    e,o=s.rename('b.test',s.pos('b.test','helper',1)); print(' rename b',e,(o or {}).get('b.test','').split('\n')[2:5])
    r=s.req('textDocument/semanticTokens/full','b.test'); d=(r or {}).get('data',[]); l=0; c=set()
    for i in range(0,len(d),5): l+=d[i]; c.add(l+1)
    print(' tokens on lines',sorted(c)); s.close()
