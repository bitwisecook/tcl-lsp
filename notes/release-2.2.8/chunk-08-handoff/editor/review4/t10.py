from drv import *; from t9 import ren
import sys
for b in ['../srv-rust','./srvA']:
    print('==',b)
    O={"tclLsp":{"features":{"diagnostics":False}}}
    # stale exports in in-document tier
    here='namespace eval ::m {}\nproc helper {} {return L}\nnamespace eval ::q {\n namespace import ::m::*\n helper\n}\n'
    for bef,aft in [('namespace eval ::m {proc helper {} {return M}}\n','namespace eval ::m {proc helper {} {return M}\nnamespace export helper}\n'),('namespace eval ::m {proc helper {} {return M}\nnamespace export helper}\n','namespace eval ::m {proc helper {} {return M}}\n'),
        ]:
        for at in ('here.tcl',):
            print('edited',ren(b,{'lib.tcl':bef,'here.tcl':here},at,'helper',edits={'lib.tcl':aft}))
            print('settled',ren(b,{'lib.tcl':aft,'here.tcl':here},at,'helper'))
    # open + rename immediately
    c={}
    for i in range(15):
        r=ren(b,{'here.tcl':'proc helper {} {}\nhelper\n','p.tcl':'helper\n'},'here.tcl','helper',delay=0); k=repr(r)[:160];c[k]=c.get(k,0)+1
    print('open+rename',c)
    c={}
    for i in range(15):
        r=ren(b,{'here.tcl':'proc helper {} {}\nhelper\n','p.tcl':'helper\n'},'here.tcl','helper',delay=1,edits={'here.tcl':'set z 1\nproc helper {} {}\nhelper\n'}); k=repr(r)[:160];c[k]=c.get(k,0)+1
    print('edit+rename',c)
    c={}
    for i in range(15):
        r=ren(b,{'here.tcl':'proc helper {} {}\nhelper\n','p.tcl':'helper\n'},'here.tcl','helper',delay=1,edits={'here.tcl':'# tcl-dialect: tcl8.4\nproc helper {} {}\nhelper\n'}); k=repr(r)[:160];c[k]=c.get(k,0)+1
    print('dialect edit+rename',c)
