# tok82.py servers: semantic tokens of a method written with each spelling must equal those of the short word
import sys,os,tempfile
sys.path.insert(0,'../wlsp')
from lsp import *
import lsp
B='''{page} {
    # Ask the editor.
    variable Editor
    set restore [expr {[string first [namespace tail [self]]. [focus]] == 0}]
    if {![{*}$Editor BeforeClose $page]} {
        return 0
    }
    next $page
    foreach q {1 2} {puts "x$q"}
    return 1
}'''
def src(w,form):
    d='oo::objdefine $Layout'if 'obj' in form else 'oo::define C'
    return f'{d} {w} deletetab {B}\n' if 'body' not in form else f'{d} {{\n{w} deletetab {B}\n}}\n'
def toks(r,t):
    D=r['data'];L=t.split('\n');o=[];l=c=0
    for i in range(0,len(D),5):
        a,b,n,k,m=D[i:i+5];l+=a;c=b if a else c+b;o.append((l,L[l][c:c+n],k))
    return o
for b in sys.argv[1:]:
    s=S(b,os.path.realpath(tempfile.mkdtemp()))
    for form,W in (('obj',['method','oo::objdefine::method','::oo::objdefine::method']),('objbody',['method','oo::objdefine::method','::oo::objdefine::method']),('cls',['method','oo::define::method','::oo::define::method']),('clsbody',['method','oo::define::method','::oo::define::method'])):
        ref=None
        for i,w in enumerate(W):
            t=src(w,form);f=f'{form}{i}.tcl';s.open(f,t);r=toks(s.rq('textDocument/semanticTokens/full',{'textDocument':{'uri':s.u(f)}}),t)
            r=[x for x in r if x[0]>(1 if 'body' in form else 0)];ref=ref or r
            print(b,form,w,len(r),'same' if r==ref else 'DIFF')
    s.close()
