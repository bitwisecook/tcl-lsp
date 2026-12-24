from drv import *; from t9 import ren
import collections,time
H={'here.tcl':'proc helper {} {}\nhelper\n','p.tcl':'helper\n'}
def late(b,gap,txt):
    s=S(b)
    for u,t in H.items(): s.open('file:///tmp/rr/'+u,t)
    time.sleep(1.5); s.change('file:///tmp/rr/here.tcl',txt,2); time.sleep(gap)
    r=s.req('textDocument/rename',dict(textDocument=dict(uri='file:///tmp/rr/here.tcl'),position=dict(line=1,character=6),newName='fresh'));s.p.kill();return str(r.get('error',{}).get('code','ok'))
for gap in (0,.05,.2,.5):
    print('own dialect gap',gap,collections.Counter(late('./srvA',gap,'# tcl-dialect: tcl8.4\nproc helper {} {}\nhelper\n') for _ in range(8)))
print('old',collections.Counter(late('../srv-rust',0,'# tcl-dialect: tcl8.4\nproc helper {} {}\nhelper\n') for _ in range(8)))
print('control, comment',collections.Counter(late('./srvA',0,'# hello\nproc helper {} {}\nhelper\n') for _ in range(8)))
def od(b):
    s=S(b)
    for u,t in {'p.tcl':'helper\n','here.tcl':'\nproc helper {} {}\nhelper\n'}.items(): s.open('file:///tmp/rr/'+u,t)
    r=s.req('textDocument/rename',dict(textDocument=dict(uri='file:///tmp/rr/here.tcl'),position=dict(line=1,character=6),newName='fresh'));s.p.kill();return str(r.get('error',{}).get('code','ok'))
print('open then rename at once',collections.Counter(od('./srvA') for _ in range(20)))
M='oo::class create ::Meta {superclass ::oo::class}\n'
lib='::Meta create ::W {method draw {} {return 1}}\n'
use='set w [::W new]\n$w draw\n'
for b in ('../srv-rust','./srvA'):
    print(b,'edited',ren(b,{'m.tcl':'set zz 1\n','lib.tcl':lib,'use.tcl':use},'lib.tcl','draw',edits={'m.tcl':M}))
    print(b,'settled',ren(b,{'m.tcl':M,'lib.tcl':lib,'use.tcl':use},'lib.tcl','draw'))
    print(b,'edited',ren(b,{'m.tcl':'set zz 1\n','lib.tcl':lib,'use.tcl':use},'use.tcl','draw',edits={'m.tcl':M}))
    print(b,'settled',ren(b,{'m.tcl':M,'lib.tcl':lib,'use.tcl':use},'use.tcl','draw'))
