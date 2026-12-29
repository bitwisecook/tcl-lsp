# comp2.py servers: `length` offered at | in nested, quoted, bracketed and open positions; not offered in literal text
import sys,tempfile,os
from lsp import *
Y=['namespace eval n {proc r {} {puts "a [string le|] b"}}','namespace eval n {proc r {} {puts "a [string le|]"}}','namespace eval n {proc r {} {puts [string le|]}}','namespace eval nn {proc r {} {puts "a [string le|] b"}}','proc r {} {puts "a [string le|] b"}','namespace eval n {puts "a [string le|] b"}','expr {[string le|','expr {[string le|}','if {[string le|','if {$a > [string le|','set x [expr {[string le|]}]']
N=[]
for b in sys.argv[1:]:
    d=tempfile.mkdtemp();s=S(b,os.path.realpath(d));bad=[]
    for i,(t,w) in enumerate([(t,1) for t in Y]+[(t,0) for t in N]):
        for crl in (0,1):
            f=f'c{i}{crl}.tcl';o=t.index('|');x=t.replace('|','')+('\nputs after\n' if crl else '\n');s.open(f,x);r=s.rq('textDocument/completion',{'textDocument':{'uri':s.u(f)},'position':pos(x,o)})
            it=r.get('items',[]) if isinstance(r,dict) else (r or [])
            if any(q['label'].strip()=='length' for q in it)!=bool(w):bad.append((t,'more' if crl else ''))
    s.close();print(b,2*len(Y+N),'wrong',len(bad),bad)
