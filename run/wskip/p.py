"""wskip: method renames where a file uses the object without spelling the method. Two builds, the same small folders.
python3 p.py 9.0 NEW OLD [only-regex]   A difference is printed with the truth: the program's output before and after the new build's edits (tclsh).
NEWNAME=Zfresh: another new name. EDIT=1: the file that uses the object is typed just before the rename, EDIT=2: the file in the middle."""
import time,sys,re,os,itertools,pathlib,shutil,subprocess,collections,json
from concurrent.futures import ThreadPoolExecutor
sys.path.insert(0,'/home/user/tcl-lsp/.claude/skills/tcl-probe');import tcl_probe as T
V,N,O=sys.argv[1:4];ED=os.environ.get('EDIT','');NW=os.environ.get('NEWNAME','zfresh');PAT=sys.argv[4] if len(sys.argv)>4 else '.';D=pathlib.Path('/tmp/r/wskip');D.mkdir(parents=True,exist_ok=True)
SRC=lambda f:f'source [file join [file dirname [info script]] {f}]\n'
# how main gets an object in $o: (extra text of lib.tcl, a third file, main)
LIB='namespace eval app {}\noo::class create ::app::Animal {\n method speak {} {return s}\n method other {} {return o}\n}\n'
G={'new':('','','set o [::app::Animal new]\n'),
'make':('proc ::app::make {} {Animal new}\n','','set o [::app::make]\n'),
'make2':('proc ::app::make {} {Animal new}\n','proc ::app::mk2 {} {make}\n','set o [::app::mk2]\n'),
'make2ret':('proc ::app::make {} {Animal new}\n','proc ::app::mk2 {} {set x [make]; return $x}\n','set o [::app::mk2]\n'),
'make3':('proc ::app::make {} {Animal new}\n','proc ::app::mk2 {} {return [make]}\nproc ::app::mk3 {} {return [mk2]}\n','set o [::app::mk3]\n'),
'inns':('','','namespace eval app {set ::o [Animal new]}\n'),
'nsvar':('','namespace eval app {variable pet [Animal new]}\n','set o $::app::pet\n'),
'nsvar2':('namespace eval app {variable pet [Animal new]}\n','','set o [set ::app::pet]\n'),
'glob':('set pet [::app::Animal new]\n','','set o $pet\n'),
'globvia':('set pet [::app::Animal new]\n','set toy $pet\n','set o $toy\n'),
'named':('::app::Animal create rex\n','','set o rex\n'),
'named2':('namespace eval app {Animal create rex}\n','','set o ::app::rex\n'),
'imp':('namespace eval app {namespace export Animal}\n','namespace import ::app::*\n','set o [Animal new]\n'),
'impq':('namespace eval app {namespace export make}\nproc ::app::make {} {Animal new}\n','namespace import ::app::*\n','set o [make]\n'),
'alias':('interp alias {} mkA {} ::app::Animal new\n','','set o [mkA]\n'),
'aliasc':('interp alias {} Cls {} ::app::Animal\n','','set o [Cls new]\n'),
'ren':('rename ::app::Animal ::Beast\n','','set o [Beast new]\n'),
'sub':('oo::class create Kid {superclass ::app::Animal}\n','','set o [Kid new]\n'),
'sub3':('','oo::class create Kid {superclass ::app::Animal}\n','set o [Kid new]\n'),
'fac':('oo::class create Shop {method sell {} {::app::Animal new}}\n','','set o [[Shop new] sell]\n'),
'fac3':('','oo::class create Shop {method sell {} {::app::Animal new}}\noo::class create Mall {method shop {} {Shop new}}\n','set o [[[Mall new] shop] sell]\n'),
'fac3v':('','oo::class create Shop {method sell {} {::app::Animal new}}\nset mall [Shop new]\n','set o [$mall sell]\n'),
'facp':('','oo::class create Shop {method sell {} {::app::Animal new}}\nproc open {} {Shop new}\n','set o [[open] sell]\n'),
'cmeth':('oo::class create Reg {self method get {} {::app::Animal new}}\n','','set o [Reg get]\n'),
'single':('oo::class create Reg {self method get {} {::app::Animal new}}\n','proc fetch {} {Reg get}\n','set o [fetch]\n'),
'clsv':('set ::K ::app::Animal\n','','set o [$::K new]\n'),
'clsp':('proc klass {} {return ::app::Animal}\n','','set o [[klass] new]\n'),
'mix':('','oo::class create Kid {mixin ::app::Animal}\n','set o [Kid new]\n'),
'mixl':('','oo::class create Kid {}\noo::define Kid mixin ::app::Animal\n','set o [Kid new]\n'),
'objmix':('','oo::object create kid\noo::objdefine kid mixin ::app::Animal\n','set o kid\n'),
'arr':('set pets(a) [::app::Animal new]\n','','set o $pets(a)\n'),
'dict':('set pets [dict create a [::app::Animal new]]\n','','set o [dict get $pets a]\n'),
'list':('set pets [list [::app::Animal new]]\n','','set o [lindex $pets 0]\n'),
'esc':('','','set o [\\x3a:app::\\x41nimal new]\n'),
'path':('','','namespace eval app {namespace eval k {namespace path ::app; set ::o [Animal new]}}\n'),
'pth2':('','namespace path ::app\n','set o [Animal new]\n'),
'bare':('','','set o [Animal new]\n'),
'bsub':('','','oo::class create Kid {superclass Animal}\nset o [Kid new]\n'),
'bmk':('','','proc mk {} {Animal new}\nset o [mk]\n'),
'cr':('','','set o [Animal create rex]\n'),
'impn':('namespace eval app {namespace export Animal}\n','namespace eval zoo {namespace import ::app::*}\n','set o [zoo::Animal new]\n'),
'impv':('namespace eval app {namespace export Animal}\n','foreach n {app} {namespace import ::${n}::*}\n','set o [Animal new]\n'),
'impsub':('namespace eval app {namespace export Animal}\n','namespace import ::app::*\n','oo::class create Kid {superclass Animal}\nset o [Kid new]\n'),
'al3':('','interp alias {} Cls {} ::app::Animal\n','set o [Cls new]\n'),
'al3n':('','interp alias {} mkA {} ::app::Animal new\n','set o [mkA]\n'),
'alch':('interp alias {} Cls {} ::app::Animal\n','interp alias {} Kls {} Cls\n','set o [Kls new]\n'),
'ren3':('','rename ::app::Animal ::Beast\n','set o [Beast new]\n'),
'renv':('','set from ::app::Animal\nrename $from ::Beast\n','set o [Beast new]\n'),
'cpc':('oo::copy ::app::Animal ::Beast\n','','set o [Beast new]\n'),
'cpc3':('','oo::copy ::app::Animal ::Beast\n','set o [Beast new]\n'),
'cpo':('set pet [::app::Animal new]\n','','set o [oo::copy $pet]\n'),
'cpo3':('set pet [::app::Animal new]\n','proc twin {} {oo::copy $::pet}\n','set o [twin]\n'),
'cpn':('set pet [::app::Animal new]\noo::copy $pet ::rex\n','','set o rex\n'),
'ioc':('set pet [::app::Animal new]\n','','set o [[info object class $pet] new]\n'),
'ioc3':('set pet [::app::Animal new]\n','proc same {x} {[info object class $x] new}\n','set o [same $pet]\n'),
'iocn':('::app::Animal create rex\n','','set o [[info object class rex] new]\n'),
'selfc':('oo::define ::app::Animal method kid {} {[self class] new}\nset pet [::app::Animal new]\n','','set o [$pet kid]\n'),
'selfo':('oo::define ::app::Animal method kid {} {[info object class [self]] new}\nset pet [::app::Animal new]\n','','set o [$pet kid]\n'),
'selfs':('oo::define ::app::Animal self method make {} {[self] new}\n','','set o [::app::Animal make]\n'),
'selfm3':('oo::define ::app::Animal self method make {} {my new}\n','proc get {} {::app::Animal make}\n','set o [get]\n'),
'nsunk':('','namespace unknown {apply {{c args} {if {$c eq "Beast"} {return [::app::Animal {*}$args]}; return -code error "unknown $c"}}}\n','set o [Beast new]\n'),
'nsunk2':('','proc unk {c args} {tailcall ::app::$c {*}$args}\nnamespace unknown unk\n','set o [Animal new]\n'),
'unk':('','rename unknown un0\nproc unknown {c args} {if {[info commands ::app::$c] ne {}} {tailcall ::app::$c {*}$args}; tailcall un0 $c {*}$args}\n','set o [Animal new]\n'),
'rt1':('','','set k Animal\nset o [::app::$k new]\n'),
'rt2':('','','set n app\nset o [::${n}::Animal new]\n'),
'rt3':('','','set k Ani\nset o [::app::${k}mal new]\n'),
'rt4':('','','set k [string cat ::ap p::Ani mal]\nset o [$k new]\n'),
'rt5':('','set ns ap\n','set o [::${ns}p::Animal new]\n'),
'rt6':('','proc kl {n} {return ::app::$n}\n','set o [[kl Animal] new]\n'),
'rt7':('','proc mk {n} {::app::$n new}\n','set o [mk Animal]\n'),
'rt8':('','proc mk {n} {::app::[string totitle $n] new}\n','set o [mk animal]\n'),
'rt9':('','foreach c [info commands ::app::A*] {set kls $c}\n','set o [$kls new]\n'),
'subs':('','oo::class create Kid {superclass ::app::Animal}\n','set o [[lindex [info class subclasses ::app::Animal] 0] new]\n'),
'inst':('::app::Animal new\n','','set o [lindex [info class instances ::app::Animal] 0]\n'),
'imp3':('namespace eval app {namespace export A*}\n','namespace import ::app::A*\n','set o [Animal new]\n'),
'impas':('namespace eval app {namespace export Animal}\n','namespace import ::app::Animal\nrename Animal Beast\n','set o [Beast new]\n'),
'impal':('namespace eval app {namespace export Animal}\n','namespace import ::app::Animal\ninterp alias {} Beast {} Animal\n','set o [Beast new]\n'),
'pnest':('','namespace eval zoo {namespace path ::app}\n','namespace eval zoo {set ::o [Animal new]}\n'),
'infor':('set pets {}\nlappend pets [::app::Animal new]\n','','foreach o $pets {}\n'),
'nsv3':('','namespace eval zoo {variable pet [::app::Animal new]}\n','namespace eval zoo {variable pet; set ::o $pet}\n'),
'upv':('set pet [::app::Animal new]\n','proc fill {v} {upvar 1 $v x; set x [::app::Animal new]}\n','fill o\n'),
'glv':('','proc fill {} {global o; set o [::app::Animal new]}\n','fill\n'),
'cor':('','proc gen {} {yield; while 1 {yield [::app::Animal new]}}\ncoroutine g gen\n','set o [g]\n'),
'ens':('proc ::app::make {} {Animal new}\nnamespace eval app {namespace export make; namespace ensemble create}\n','','set o [app make]\n'),
'set':('proc ::app::set {args} {Animal new}\n','','set o [app::set]\n'),
'arg':('proc use {o} {upvar #0 o g; set g $o}\nproc go {} {use [::app::Animal new]}\n','','go\n'),
'cb':('proc with {cmd} {uplevel #0 [list set o [::app::Animal new]]; uplevel #0 $cmd}\n','','with {}\n')}
# what main does with $o: lit has the name (an edit is due), the others only a part of it
U={'lit':'puts [$o speak]','m':'set m other\nputs [$o $m]','mw':'foreach m {speak other} {puts [$o $m]}','mcat':'set p spe\nputs [$o ${p}ak]','mcat2':'puts [$o sp[string cat eak]]','esc':'puts [$o sp\\x65ak]','escv':'set m sp\\u0065ak\nputs [$o $m]','fmt':'puts [$o [format %sak spe]]','glob':'foreach m [info object methods $o -all] {if {[string match sp* $m]} {puts [$o $m]}}','all':'puts [lsort [info object methods $o -all]]','mm':'foreach m [lsort [info object methods $o -all]] {if {$m ni {destroy new create}} {puts [$o $m]}}','sw':'foreach m [info object methods $o -all] {switch -glob $m {sp* {puts [$o $m]}}}','read':'set m [string range xspeaky 1 5]\nputs [$o $m]','rev':'puts [$o [string reverse kaeps]]','my':'oo::objdefine $o method zz {} {set m spe; my ${m}ak}\nputs [$o zz]','fwd':'oo::objdefine $o forward ff my speak\nputs [$o ff]','del':'catch {oo::objdefine $o deletemethod zfresh} e\nputs $e','new':'puts [catch {$o zfresh}]','ov':'oo::objdefine $o method zfresh {} {return mine}\nputs [$o zfresh][$o speak]','cls':'puts [info class methods [info object class $o]]','ev':'eval "\\$o sp" ak','none':'puts [$o other]','cnt':'puts [llength [info object methods $o -all]]','full':'puts [lsort [::info object methods $o -all]]','pre':'puts [lsort [info obj meth $o -all]]','lsti':'puts [lsort [eval [list info object methods $o -all]]]','strc':'puts [lsort [eval "info object methods $o -all"]]','infv':'set i info\nputs [lsort [$i object methods $o -all]]','infa':'interp alias {} meths {} info object methods\nputs [lsort [meths $o -all]]','infq':'puts [lsort [info {object} "methods" $o -all]]','infn':'puts [lsort [namespace eval :: [list info object methods $o -all]]]','infs':'set sub methods\nputs [lsort [info object $sub $o -all]]','iflst':'if {"other" in [info object methods $o -all]&&[llength [info object methods $o -all]]==2} {puts both} else {puts less}'}
CASES=[f'{l}.{g}.{u}' for l in('src','inc','ns') for g in G for u in U if re.search(PAT,f'{l}.{g}.{u}') and (g in('bare','bsub','bmk','cr'))==(l=='ns')]
def files(k):
    l,g,u=k.split('.');a,b,c=G[g]
    if l=='src':return {'lib.tcl':LIB+a,'mid.tcl':SRC('lib.tcl')+b,'main.tcl':SRC('mid.tcl')+c+U[u]+'\n'}
    return {'lib.tcl':LIB+a,'mid.tcl':b or '# nothing\n','use.tcl':c+U[u]+'\n','main.tcl':SRC('lib.tcl')+SRC('mid.tcl')+(f'namespace eval app {{{SRC("use.tcl")}}}\n' if l=='ns' else SRC('use.tcl'))}
def put(d,F):
    shutil.rmtree(d,ignore_errors=True);d.mkdir(parents=True)
    for f,t in F.items():(d/f).write_text(t)
def ask(b,k):
    F=files(k);d=D/b/(k+ED);put(d,F);e=next(f for f in('use.tcl','main.tcl') if f in F)
    if ED=='1':(d/e).write_text('# empty\n' if e=='use.tcl' else SRC('mid.tcl'))
    if ED=='2':(d/'mid.tcl').write_text('# empty\n'if e=='use.tcl' else SRC('lib.tcl'));e='mid.tcl'
    with T.LspSession(d,pathlib.Path('/home/user/bin/tcl-lsp-server-'+b),60) as s:
        C=s.client;n=0
        while not C.send_request('workspace/executeCommand',{'command':'tcl-lsp.workspaceDiagnosticsIdle'},timeout=60):pass
        t=F['lib.tcl'];i=t.index('speak');l=t.count('\n',0,i);c=i-(t.rfind('\n',0,i)+1);u=s.open(d/'lib.tcl','tcl'+V)
        if ED:w=s.open(d/e,'tcl'+V);time.sleep(.3);C.send_notification('textDocument/didChange',{'textDocument':{'uri':w,'version':9},'contentChanges':[{'text':F[e]}]})
        try:r=C.send_request('textDocument/rename',{'textDocument':{'uri':u},'position':{'line':l,'character':c},'newName':NW},timeout=60) or {}
        except RuntimeError as e:return 'refused '+re.sub(r'\s+',' ',str(e))[:260].replace(str(d),'')
    E=[(u.rsplit('/',1)[1],e['range']['start']['line'],e['range']['start']['character'],e['range']['end']['character'],e['newText']) for u,x in(r.get('changes') or {}).items() for e in x]+[(x['textDocument']['uri'].rsplit('/',1)[1],e['range']['start']['line'],e['range']['start']['character'],e['range']['end']['character'],e['newText']) for x in r.get('documentChanges') or [] if 'edits' in x for e in x['edits']]
    return sorted(set(E))
def run(d):
    o=subprocess.run(['/tmp/steward/bin/tclsh'+V,'main.tcl'],cwd=d,capture_output=True,text=True,timeout=20);return o.returncode,o.stdout,o.stderr.split('\n')[0]
def truth(k,E):
    F=files(k);d=D/'t'/k;put(d,F);a=run(d)
    for f,l,c,e,x in sorted(E,reverse=True):
        L=F[f].split('\n');L[l]=L[l][:c]+x+L[l][e:];F[f]='\n'.join(L)
    put(d,F);b=run(d);f=lambda r:(r[0],r[1].replace('speak',NW),r[2].replace('speak',NW));srt=lambda r:(r[0],' '.join(sorted(r[1].split())),r[2])
    return 'program broken anyway' if a[0] else 'same output' if srt(f(a))==srt(f(b)) else f'BREAKS {a[1]!r} -> {b[1]!r} {b[2]}'
if __name__=='__main__':
    with ThreadPoolExecutor(int(os.environ.get('J','4'))) as e:R=dict(zip(((b,k) for k in CASES for b in(N,O)),e.map(lambda x:ask(*x),((b,k) for k in CASES for b in(N,O)))))
    C=collections.Counter()
    for k in CASES:
        n,o=R[N,k],R[O,k];kind=lambda r:'refused' if isinstance(r,str) else 'made'
        tr={b:truth(k,R[b,k]) if kind(R[b,k])=='made' else '' for b in(N,O)}
        for b in(N,O):C[b,kind(R[b,k]),tr[b].split(' ')[0]]+=1
        if n!=o:
            C['DIFF']+=1;C['DIFF',kind(o),kind(n),tr[N].split(' ')[0]]+=1;print('DIFF',k,'\n   new',n,tr[N],'\n   old',o,tr[O])
        elif tr[N].startswith('BREAKS') and os.environ.get('SHOW'):print('both',k,tr[N])
    if os.environ.get('OUT'):json.dump({f'{b} {k}':r for (b,k),r in R.items()},open(os.environ['OUT'],'w'))
    print('TOTAL',len(CASES));[print('  ',k,v) for k,v in sorted(C.items(),key=str)]
