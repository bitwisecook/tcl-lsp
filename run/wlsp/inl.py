# inl.py servers: inline proc and extract proc on bodies that look at the frames above them
import sys,tempfile,os
from lsp import *
B={'ap':'puts [apply {{} {info level}}]','ns':'namespace eval ::ns {puts [info level]}','apu':'puts [apply {{} {upvar 2 z v; info exists v}}]','ok':'puts [string length abc]','ok2':'puts [apply {{} {string length x}}]'}
for b in sys.argv[1:]:
    s=S(b,os.path.realpath(tempfile.mkdtemp()));o=[]
    for k,t in B.items():
        a='proc f {a} {\n    %s\n}\nproc g {} {\n    f 1\n}\ng\n'%t;e='proc g {} {\n    set x 1\n    %s\n    puts $x\n}\ng\n'%t
        for w,x,p0,p1 in (('inl',a,a.index('f 1'),a.index('f 1')+1),('ext',e,e.index(t),e.index(t)+len(t))):
            f=w+k+'.tcl';s.open(f,x);s.settle(f)
            r=s.rq('textDocument/codeAction',{'textDocument':{'uri':s.u(f)},'range':{'start':pos(x,p0),'end':pos(x,p1)},'context':{'diagnostics':[]}})
            o.append((w,k,[(q['title'][:40],(q.get('disabled') or {}).get('reason','')[:60]) for q in r or [] if ('nline' in q['title'] or 'xtract' in q['title']) and 'proc' in q['title'].lower()] if isinstance(r,list) or r is None else r))
    s.close();print(b);[print('  ',*q) for q in o]
