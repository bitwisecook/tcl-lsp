# comp.py server V [pol]: completion of `[string le|` in executable and other places
import sys,os,tempfile;from lsp import *
from concurrent.futures import ThreadPoolExecutor
b,V=sys.argv[1:3]
W={ # wrapper: text with @ for a command position
'top':'@','proc':'proc p {a} {\n@\n}','pp':'proc p {} {proc q {} {\n@\n}}','if':'if {1} {\n@\n}','else':'if {0} {} else {@}','wh':'while {0} {@}','fe':'foreach x {1 2} {@}','for':'for {set i 0} {$i<2} {incr i} {@}','ns':'namespace eval n {\n@\n}','nsb':'puts [namespace eval n {@}]','cat':'catch {@}','cab':'if {[catch {@} m]} {}','ul':'proc p {} {uplevel 1 {@}}','ev':'eval {@}','sw':'switch a {a {@} default {}}','swp':'switch a a {@}','after':'after 10 {@}','time':'time {@} 3','nsp':'namespace eval n {proc p {} {@}}',
'xq':'set z "@','xl':'set z {@}','xb':'set z {a {@}}','cm':'# @','cl':'proc p {} {\n# @\n}'}
if V>='8.5':W.update({'app':'apply {{x} {@}} 1','apb':'puts [apply {{x} {@}} 1]','df':'dict for {k v} {a b} {@}'})
if V>='8.6':W.update({'try':'try {@} finally {}','fin':'try {} finally {@}','onn':'try {} on error {e} {@}','m':'oo::class create C {method m {} {@}}','mp':'oo::class create C {method m {} {proc z {} {@}}}','ctor':'oo::class create C {constructor {} {@}}','od':'oo::define C {method m {} {@}}','lm':'lmap x {1 2} {@}'})
P={ # place: command text with | for the cursor
'arg':'set c [string le| abc]','argo':'set c [string le|','q':'puts "x [string le| abc]"','qo':'puts "x [string le|"','idx':'puts $a([string le| abc])','idxo':'set a([string le|','ex':'set c [expr {[string le| abc] > 1}]','exo':'set c [expr {[string le|','cond':'if {[string le| abc]} {puts a}','whc':'while {[string le| $x] < 3} {break}','stm':'string le| abc','semi':'set a 1; string le| abc','nest':'puts [list [string le| abc] b]','exi':'set c [expr {$a([string le| abc]) + 1}]','tern':'set c [expr {$b ? [string le| x] : 2}]','exq':'set c [expr {"$b [string le| x]" eq "a"}]','ret':'return [string le| abc]','dq':'puts "$a([string le| q])"',
'-esc':'puts "x \\[string le| abc\\]"','-br':'puts {[string le| abc]}','-exb':'set c [expr {{[string le| abc]} eq "a"}]','-lit':'puts "string le| abc"','-var':'puts [$string le| abc]'}
NEG={'xl','xb','cm','cl'}
def one(k):
    w,p=k;t='set a(1) 1\nset b 2\nset x 3\n'+W[w].replace('@',P[p])+'\n'
    if w=='xq':t='set a(1) 1\n'+W[w].replace('@','[list '+P[p]+']"')+'\n'
    o=t.index('|');t=t.replace('|','',1)
    d=tempfile.mkdtemp();s=S(b,d,{'dialect':'tcl'+V})
    try:
        s.open('a.tcl',t);s.settle('a.tcl',20);r=s.rq('textDocument/completion',{'textDocument':{'uri':s.u('a.tcl')},'position':pos(t,o)})
        it=r.get('items',r) if isinstance(r,dict) else (r or []);g=any(isinstance(x,dict) and x.get('label')=='length' for x in it) if isinstance(it,list) else r
    finally:s.close()
    return k,g,(w not in NEG and not p.startswith('-')),t
K=[(w,p) for w in W for p in P if not (w=='xq' and ('"' in P[p] or p.endswith('o')))]
if len(sys.argv)>3:i,n=map(int,sys.argv[3].split('/'));K=K[i::n]
with ThreadPoolExecutor(6) as e:L=list(e.map(one,K))
bad=[(k,g,w) for k,g,w,t in L if g!=w]
print(b,V,len(L),'differ',len(bad));import collections
print(' missing',collections.Counter(k[0] for k,g,w in bad if w).most_common(12),collections.Counter(k[1] for k,g,w in bad if w).most_common(12));print(' extra',[k for k,g,w in bad if not w][:30])
if len(bad)<60:print(' ',[k for k,g,w in bad if w])
json.dump({'.'.join(k):[g,w] for k,g,w,t in L},open(f'c-{b}-{V}-{len(L)}','w'))
