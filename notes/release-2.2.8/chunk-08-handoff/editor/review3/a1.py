import sys,os; sys.path.insert(0,'/tmp/claude-0/s/409314351984/scratchpad/review3')
from lsp import *
W='/tmp/claude-0/s/409314351984/scratchpad/review3/ws'
def session(cfg={}):
    c=L.__new__(L); c.cfg=cfg
    old=L.__init__
    c.__init__(sys.argv[1],'file://'+W,dict(workspace=dict(configuration=True,workspaceFolders=True)))
    return c
_i=L.__init__
def init(s,b,root=None,caps={}):
    cfg=getattr(s,'cfg',{}); _i(s,b,root,caps); s.cfg=cfg
L.__init__=init
def apply(t,edits):
    ls=t.split('\n')
    for e in sorted(edits,key=lambda e:(-e['range']['start']['line'],-e['range']['start']['character'])):
        a,b=e['range']['start'],e['range']['end']; l=ls[a['line']]; ls[a['line']]=l[:a['character']]+e['newText']+l[b['character']:]
    return '\n'.join(ls)
def ren(c,u,t,name,new='fresh',off=0,wait=True):
    i=c.areq('textDocument/rename',dict(textDocument=dict(uri=u),position=pos(t,t.index(name)+1),newName=new)); return c.wait(i) if wait else i
def show(r,texts):
    if not isinstance(r,dict): print('  ->',r); return
    for u,t in texts.items(): print('  ',u.split('/')[-1],repr(apply(t,r.get('changes',{}).get(u,[]))))
def scen(title,here,name,files,edits,diag=False,delay=0.8,new='fresh'):
    for f in os.listdir(W):
        if f.endswith('.tcl'): os.unlink(W+'/'+f)
    for f,t in files.items(): open(W+'/'+f,'w').write(t)
    c=session({'features':{'diagnostics':diag}}); time.sleep(1.0)
    us={f:'file://'+W+'/'+f for f in files}
    for f,t in files.items(): c.open(us[f],t)
    time.sleep(delay)
    # prime
    c.req('textDocument/references',dict(textDocument=dict(uri=us[here]),position=pos(files[here],files[here].index(name)+1),context=dict(includeDeclaration=True)))
    v=2; cur=dict(files)
    for f,t in edits.items(): c.change(us[f],t,v); cur[f]=t
    if len(sys.argv)>2: time.sleep(float(sys.argv[2]))
    r=ren(c,us[here],cur[here],name,new)
    print(title); show(r,{us[f]:t for f,t in cur.items()}); c.p.kill()
if __name__=='__main__':
    scen('control: no edit, sourced under ::x','lib.tcl','helper',{'lib.tcl':'proc helper {} {return 1}\n','main.tcl':'namespace eval ::x {source lib.tcl}\nputs [::x::helper]\n'},{})
    scen('main edited, same site','lib.tcl','helper',{'lib.tcl':'proc helper {} {return 1}\n','main.tcl':'namespace eval ::x {source lib.tcl}\nputs [::x::helper]\n'},{'main.tcl':'set z 1\nnamespace eval ::x {source lib.tcl}\nputs [::x::helper]\n'})
    scen('main edited, source site moves into ::x','lib.tcl','helper',{'lib.tcl':'proc helper {} {return 1}\n','main.tcl':'source lib.tcl\nputs [helper]\n'},{'main.tcl':'namespace eval ::x {source lib.tcl}\nputs [::x::helper]\n'})
    scen('main edited, source site ::x -> ::y','lib.tcl','helper',{'lib.tcl':'proc helper {} {return 1}\n','main.tcl':'namespace eval ::x {source lib.tcl}\nputs [::x::helper]\n'},{'main.tcl':'namespace eval ::y {source lib.tcl}\nputs [::y::helper]\n'})
    scen('lib edited under ::x','lib.tcl','helper',{'lib.tcl':'proc helper {} {return 1}\n','main.tcl':'namespace eval ::x {source lib.tcl}\nputs [::x::helper]\n'},{'lib.tcl':'set q 1\nproc helper {} {return 1}\n'})
    scen('class introduced by edit, cursor on consumer method','use.tcl','draw',{'use.tcl':'set w [::Widget new]\nputs [$w draw]\n','cls.tcl':'set a 1\n'},{'cls.tcl':'oo::class create ::Widget {method draw {} {return 1}}\n'})
    scen('subclass introduced by edit, third file dispatches','base.tcl','draw',{'base.tcl':'oo::class create ::Widget {method draw {} {return 1}}\n','use.tcl':'set g [::Gadget new]\nputs [$g draw]\n','sub.tcl':'set a 1\n'},{'sub.tcl':'oo::class create ::Gadget {superclass ::Widget}\n'})
    scen('same, with subclass settled','base.tcl','draw',{'base.tcl':'oo::class create ::Widget {method draw {} {return 1}}\n','use.tcl':'set g [::Gadget new]\nputs [$g draw]\n','sub.tcl':'oo::class create ::Gadget {superclass ::Widget}\n'},{})
    scen('proc introduced by edit, cursor on consumer','use.tcl','helper',{'use.tcl':'puts [helper]\n','d.tcl':'set a 1\n'},{'d.tcl':'proc helper {} {return 1}\n'})
