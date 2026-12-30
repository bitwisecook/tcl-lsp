# refs.py servers: Find References after a rename or alias and a second definition; each occurrence is marked with the definition it belongs to
import sys,tempfile,os,re
from lsp import *
# «Xp» marks an occurrence of p that belongs to group X
T={'rr':'proc «Ap» {} {return a}\nrename «Ap» oldp\nproc «Bp» {} {return [oldp]b}\nputs [«Bp»]\n«Bp»\n',
'rr2':'proc «Ap» {} {return a}\nputs [«Ap»]\nrename «Ap» oldp\nproc «Bp» {} {return b}\nputs [«Bp»]\n',
'none':'proc «Ap» {} {return a}\nputs [«Ap»]\n«Ap»\n',
'two':'proc «Ap» {} {return a}\nputs [«Ap»]\nrename «Ap» {}\nproc «Bp» {} {return b}\nputs [«Bp»]\n',
'ns':'namespace eval n {proc «Ap» {} {return a}}\nrename n::«Ap» n::oldp\nnamespace eval n {proc «Bp» {} {return b}}\nputs [n::«Bp»]\n',
'q':'proc ::«Ap» {} {return a}\nrename ::«Ap» ::oldp\nproc ::«Bp» {} {return b}\nputs [::«Bp»][«Bp»]\n',
'imp':'namespace eval s {proc «Ap» {} {return s}; namespace export «Ap»}\nnamespace eval o {proc «Bp» {} {return o}; namespace export «Bp»}\nnamespace eval d {namespace import ::s::«Ap»}\nputs [d::«Ap»]\nputs [o::«Bp»]\n',
'al':'namespace eval s {proc «Ap» {} {return s}; namespace export «Ap»}\nproc other {} {return other}\nproc third {} {return third}\nnamespace eval d {namespace import ::s::«Ap»}\ninterp alias {} ::d::p {} ::other\nputs [d::«Cp»]\ninterp alias {} ::d::p {} ::third\n',
'fi':'namespace eval s {proc «Ap» {} {return s}; namespace export «Ap»}\nnamespace eval o {proc «Bp» {} {return o}; namespace export «Bp»}\nnamespace eval d {namespace import ::s::«Ap»}\nnamespace eval s {namespace import -force ::o::«Bp»}\nputs [d::«Cp»]\n'}
for b in sys.argv[1:]:
    s=S(b,os.path.realpath(tempfile.mkdtemp()));bad=0
    for k,t in T.items():
        x='';M=[]
        for i,c in enumerate(re.split(r'«(.)(\w+)»',t)):
            if i%3==1:g=c
            elif i%3==2:M.append((g,len(x)));x+=c
            else:x+=c
        f=k+'.tcl';s.open(f,x);s.settle(f)
        for g,o in M:
            if g=='C':continue
            r=s.rq('textDocument/references',{'textDocument':{'uri':s.u(f)},'position':pos(x,o),'context':{'includeDeclaration':True}})
            got=sorted(off(x,q['range']['end'])-1 for q in r or [] if q['uri'].endswith('/'+f)) if isinstance(r,list) else r
            other=[p for h,p in M if h!=g and got and p in got];want=[p for h,p in M if h==g];miss=[p for p in want if not got or p not in got]
            if other or miss:bad+=1;print('  ',b,k,g,'at',pos(x,o)['line'],'foreign lines',[pos(x,p)['line'] for p in other],'missing lines',[pos(x,p)['line'] for p in miss])
    s.close();print(b,'wrong',bad)
