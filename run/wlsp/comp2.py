# comp2.py servers: `length` offered at | in nested, quoted, bracketed and open positions; not offered in literal text
import sys,tempfile,os
from lsp import *
Y=['puts "x [string le|"','puts "x [string le|]"','puts "x [string le|\nset b 1','puts [namespace eval n {set c [string le|]}]','puts "$a([string le|])"','puts "$a([string le|"','expr {"$b [string le|]"}','oo::class create C {method m {} {proc z {} {return [string le| abc]}}}','proc a {} {proc b {} {return [string le| x]}}','apply {{} {return [string le| x]}}','uplevel 1 {set q [string le| x]}','expr {$a([string le|])}','expr {[string le|','set a([string le|]) 1','puts [set a([string le| b])]','if {[string le|]} {}','proc p {} {foreach i {1 2} {puts [string le| $i]}}','proc p {} {\n  puts [string le|\n  puts b\n}','oo::define C method q {} {puts [string le|]}','namespace eval n {proc r {} {puts "a [string le|] b"}}','catch {puts "[string le|]"} m','switch $x {a {puts [string le|]}}','while {[string le|] > 1} {}','puts "a\\"b [string le|]"','set x "[list a [string le|]]"','puts "[string trim [string le|"']
N=['puts {x [string le|]}','puts "x \\[string le|"','# [string le|','set s {a [string le| b}','puts "string le|"','puts {$a([string le|])}','expr {{[string le|]}}']
for b in sys.argv[1:]:
    d=tempfile.mkdtemp();s=S(b,os.path.realpath(d));bad=[]
    for i,(t,w) in enumerate([(t,1) for t in Y]+[(t,0) for t in N]):
        for crl in (0,1):
            f=f'c{i}{crl}.tcl';o=t.index('|');x=t.replace('|','')+('\nputs after\n' if crl else '\n');s.open(f,x);r=s.rq('textDocument/completion',{'textDocument':{'uri':s.u(f)},'position':pos(x,o)})
            it=r.get('items',[]) if isinstance(r,dict) else (r or [])
            if any(q['label'].strip()=='length' for q in it)!=bool(w):bad.append((t,'more' if crl else ''))
    s.close();print(b,2*len(Y+N),'wrong',len(bad),bad)
