from drv import *; from t9 import ren
import collections
def rep(n,f):
    c=collections.Counter(repr(f())[:230] for _ in range(n)); return dict(c)
for b in ['../srv-rust','./srvA']:
    print('==',b)
    here='namespace eval ::m {proc helper {} {return M}}\nnamespace eval ::q {\n namespace import ::m::*\n helper\n}\n'
    E='namespace eval ::m {namespace export helper}\n';N='set zz 1\n'
    for bef,aft in ((N,E),(E,N)):
        print('edited ',ren(b,{'lib.tcl':bef,'here.tcl':here},'here.tcl','helper',edits={'lib.tcl':aft}))
        print('settled',ren(b,{'lib.tcl':aft,'here.tcl':here},'here.tcl','helper'))
    H={'here.tcl':'proc helper {} {}\nhelper\n','p.tcl':'helper\n'}
    print('peer dialect',rep(8,lambda:ren(b,H,'here.tcl','helper',delay=1,edits={'p.tcl':'# tcl-dialect: tcl8.4\nhelper\n'})))
    print('many opens',rep(4,lambda:ren(b,dict(H,**{'o%d.tcl'%i:'proc o%d {} {helper}\n'%i*50 for i in range(30)}),'here.tcl','helper',delay=0)))
    def burst():
        s=S(b)
        for u,t in H.items(): s.open('file:///tmp/rr/'+u,t)
        time.sleep(1)
        i=s.send('textDocument/rename',dict(textDocument=dict(uri='file:///tmp/rr/here.tcl'),position=dict(line=0,character=6),newName='fresh'))
        for k in range(5): s.open('file:///tmp/rr/n%d.tcl'%k,'set a 1\n')
        r=s.wait(i);s.kill();return r.get('error') or 'ok'
    import time
    print('open others during',rep(8,burst))
    def cfg():
        s=S(b)
        for u,t in H.items(): s.open('file:///tmp/rr/'+u,t)
        time.sleep(1)
        s.note('workspace/didChangeConfiguration',dict(settings=dict(tclLsp=dict(dialect='tcl9.0'))))
        i=s.send('textDocument/rename',dict(textDocument=dict(uri='file:///tmp/rr/here.tcl'),position=dict(line=0,character=6),newName='fresh'))
        r=s.wait(i);s.kill();return r.get('error') or 'ok'
    print('dialect config',rep(8,cfg))
    def unopened():
        s=S(b); s.open('file:///tmp/rr/p.tcl','helper\n');time.sleep(1)
        r=s.req('textDocument/rename',dict(textDocument=dict(uri='file:///tmp/rr/nothere.tcl'),position=dict(line=0,character=6),newName='fresh'))
        s.kill();return r.get('error') or r['result']
    print('unopened',unopened())
    for n in (3,4,5,6):
        def ch(depth,frm):
            d={'main.tcl':'set zz 1\n'}
            for i in range(1,depth+1): d['f%d.tcl'%i]=('namespace eval n%d {source f%d.tcl}\n'%(i,i+1) if i<depth else 'proc helper {} {return 1}\n')
            path=''.join('n%d::'%i for i in range(1,depth))
            aft='namespace eval ::x {source f1.tcl}\nputs [::x::%shelper]\n'%path
            r1=ren(b,d,frm,'helper',edits={'main.tcl':aft},delay=1); r2=ren(b,dict(d,**{'main.tcl':aft}),frm,'helper',delay=2)
            f=lambda r:r if r is None or 'code' in r else {u:r[u] for u in ('main.tcl','f%d.tcl'%depth)}
            return f(r1),f(r2)
        print('chain',n,'from main',ch(n,'main.tcl')); print('chain',n,'from lib',ch(n,'f%d.tcl'%n))
