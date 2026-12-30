import sys,subprocess as P,json,os,tempfile
sys.path.insert(0,os.path.dirname(os.path.abspath(__file__)))
from lsp import S
b=sys.argv[1]
def tcl(files,main,v='8.6'):
    d=tempfile.mkdtemp(); [open(f'{d}/{k}','w').write(t) for k,t in files.items()]
    r=P.run([f'tclsh{v}',main],cwd=d,capture_output=True,text=True); return (r.stdout+r.stderr)[:200]
def ren(tag,files,n,needle,off=0,nth=0,new='fresh'):
    s=S(b,files); e,o=s.rename(n,s.pos(n,needle,off,nth),new); main='main.tcl' if 'main.tcl' in files else n
    w=tcl(files,main)
    if o is None: print(tag,'REFUSED/none:',str(e)[:250])
    else:
        g=tcl(o,main); print(tag,'same' if g.replace(new,needle) ==w or g==w else 'BROKEN','| before:',w.strip()[:120],'| after:',g.strip()[:160]); 
        if g!=w: print(json.dumps(o)[:900])
    s.close()
ren('3539-1',{'a.tcl':'namespace eval a {namespace export helper; proc helper {} {return a}}\nnamespace eval c {namespace import ::a::helper; proc u {} {helper}}\nputs [c::u]\n'},'a.tcl','helper',nth=1)
ren('3539-2',{'a.tcl':'proc {helper} {} {return q}\nputs [helper]\n'},'a.tcl','helper')
ren('3539-3',{'a.tcl':'proc helper {} {return q}\nputs [eval helper]\n'},'a.tcl','helper')
ren('3539-4',{'a.tcl':'oo::class create Widget {method draw {} {return d}; method two {} {return [my draw]2}}\nset w [Widget new]\nputs [$w draw][$w two]\n'},'a.tcl','draw')
ren('3539-5',{'a.tcl':'namespace eval pkg {variable version 1}\nnamespace eval pkg {puts $version}\n'},'a.tcl','version')
f={'lib.tcl':'namespace eval e {proc helper {} {return 1}; proc w {} {return [helper][e helper]}}\nproc out {} {return [e helper][::e::helper]}\n','main.tcl':'source lib.tcl\nnamespace eval e {namespace export helper; namespace ensemble create}\nputs [e helper][e::w][out]\n'}
ren('3539-6 def',f,'lib.tcl','helper'); ren('3539-6 call',f,'lib.tcl','e helper',2); ren('3539-6 export',f,'main.tcl','helper')
