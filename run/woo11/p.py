"""woo11: the class reports of pull request 11 (chunk 14, #3619): W161, W001, W315, W308, E002, E003.   python3 p.py V NEW OLD
Every program = setup + a change that reaches the class by one of many ROUTES + one call. tclsh V decides.
FALSE: a report that OLD doesn't give, in a program that runs without an error. ELSEWHERE: the program fails, but on another line.
SEED/N take a random part (N=0: all), ONLY=regex. Programs lie in /tmp/r/woo11/V/NAME/main.tcl."""
import sys,os,re,subprocess,collections,random,shutil,json
from concurrent.futures import ThreadPoolExecutor
V=sys.argv[1];B=sys.argv[2:];v=float(V);D=f'/tmp/r/woo11/{V}';CODES=('W161','W001','W315','W308','E002','E003','W159','W127')
T=f'/tmp/steward/bin/tclsh{V}';P={}
def add(k,t):P[k]=t
body=lambda c:'{\n'+''.join('  '+x+'\n' for x in c)+'}'
# a change: commands of a class body (side 'define') or of an object (side 'objdefine') for the target T
def routes(cmd,tgt,c):
    b=body(c);w=lambda t,s=cmd:''.join(f'{s} {t} {x}\n' for x in c);q=b
    yield 'body',f'{cmd} {tgt} {b}\n'
    yield 'words',w(tgt)
    yield 'var',f'set k {tgt}\n'+w('$k')
    yield 'proc',f'proc ext {{k d}} {{ {cmd} $k $d }}\next {tgt} {b}\n'
    yield 'procfix',f'proc ext {{}} {{\n{cmd} ::{tgt} {b}\n}}\next\n'
    yield 'loop',f'foreach k {{{tgt}}} {{\n'+w('$k')+'}\n'
    yield 'eval',f'eval [list {cmd} {tgt} {b}]\n'
    yield 'evaltext',f'eval {{{cmd} {tgt} {b}}}\n'
    yield 'uplevel',f'uplevel #0 {{{cmd} {tgt} {b}}}\n'
    yield 'ns',f'namespace eval ::q {{\n{cmd} ::{tgt} {b}\n}}\n'
    yield 'path',f'namespace eval ::q {{\nnamespace path ::oo\n{cmd[4:]} ::{tgt} {b}\n}}\n'
    yield 'alias',f'interp alias {{}} ext {{}} {cmd} {tgt}\next {b}\n'
    yield 'cmdvar',f'set k {cmd}\n$k {tgt} {b}\n'
    yield 'expand',f'set k [list {cmd} {tgt}]\n{{*}}$k {b}\n'
    yield 'apply',f'apply {{{{k d}} {{ {cmd} $k $d }}}} {tgt} {b}\n'
    yield 'if',f'if {{[info exists tcl_version]}} {{\n{cmd} {tgt} {b}\n}}\n'
    yield 'catch',f'catch {{\n{cmd} {tgt} {b}\n}}\n'
    yield 'src',f'@SRC@{cmd} {tgt} {b}\n@END@'
    yield 'srcvar',f'set k {tgt}\n@SRC@'+w('$k')+'@END@'
    yield 'srcproc',f'@SRC@proc ext k {{\n'+w('$k')+f'}}\n@END@ext {tgt}\n'
    yield 'interp',f'interp eval {{}} {{{cmd} {tgt} {b}}}\n'
    yield 'trace',f'proc ext args {{{cmd} ::{tgt} {b}}}\ntrace add variable k write ext\nset k 1\n'
    yield 'after',f'after 0 {{{cmd} {tgt} {b}; set kk 1}}\nvwait kk\n'
    yield 'late',f'@LATE@{cmd} {tgt} {b}\n'
MAKE={ # n, body
'create':lambda n,c,m:f'{m} create {n} {body(c)}\n',
'later':lambda n,c,m:f'{m} create {n}\noo::define {n} {body(c)}\n',
'words':lambda n,c,m:f'{m} create {n}\n'+''.join(f'oo::define {n} {x}\n' for x in c),
'helper':lambda n,c,m:f'proc mk {{n d}} {{ {m} create $n $d }}\nmk ::{n} {body(c)}\n',
'computed':lambda n,c,m:f'set k {n[0]}\nappend k {n[1:] or "{}"}\n{m} create $k {body(c)}\n',
'ns':lambda n,c,m:f'namespace eval ::q {{\n{m} create ::{n} {body(c)}\n}}\n',
'if':lambda n,c,m:f'if {{[info commands ::{n}] eq ""}} {{\n{m} create {n} {body(c)}\n}}\n',
'renamed':lambda n,c,m:f'{m} create {n}0 {body(c)}\nrename {n}0 {n}\n',
'src':lambda n,c,m:f'@SRC@{m} create {n} {body(c)}\n@END@',
'twice':lambda n,c,m:f'{m} create {n} {{method other {{}} {{}}}}\n{n} destroy\n{m} create {n} {body(c)}\n'}
C='oo::class'
def grp(g,setup,changes,calls,makes=('create',),n='C',cb=None,m=C,min_=8.6):
    if v<min_:return
    for mk in makes:
        s=MAKE[mk](n,cb,m) if cb is not None else ''
        for ck,(side,tgt,cs) in changes.items():
            for rk,r in (routes(side,tgt,cs) if side else [('-',cs)]):
                for i,call in enumerate(calls):
                    add(f'{g}.{mk}.{ck}.{rk}.{i}',(setup+s+r+call+'\n') if '@LATE@' not in r else setup+s+call+'\n'+r.replace('@LATE@',''))
NO=(None,None,'')
d,o='oo::define','oo::objdefine'
ALLM=tuple(MAKE)
# A class methods
X='oo::class create X {method f args {return x}}\noo::class create Y {method f args {return y[next {*}$args]}}\n'
cm=['self method f {x} {return $x}','method m {} {return m}']
CA={'no':NO,'self':(d,'C',['self method f args {return 2}']),'selfbody':(d,'C',['self {method f args {return 2}}']),'obj':(o,'C',['method f args {return 2}']),'fwd':(d,'C',['self forward f list 1']),'objfwd':(o,'C',['forward f list 1']),
'mix':(o,'C',['mixin X']),'selfmix':(d,'C',['self mixin X']),'filt':(d,'C',['self method g args {return g}','self filter g']),'objfilt':(o,'C',['method g args {return g}','filter g']),
'unk':(d,'C',['self method unknown {n args} {return u}']),'unkdel':(o,'C',['deletemethod f','method unknown {n args} {return u}']),'del':(o,'C',['deletemethod f']),'ren':(o,'C',['renamemethod f h']),'renin':(o,'C',['renamemethod f h','method f args {return r}']),
'unex':(o,'C',['unexport f']),'meta':(None,None,'oo::class create M {superclass oo::class\nmethod f args {return meta}}\noo::objdefine C class M\noo::objdefine C deletemethod f\n'),
'destroy':(None,None,'C destroy\noo::class create C {self method f args {return 2}}\n'),'rename':(None,None,'rename C D\noo::class create C {self method f args {return 2}}\n'),'renproc':(None,None,'rename C D\nproc C args {return p}\n'),'copy':(None,None,'oo::copy C D\nC destroy\noo::objdefine D method f args {return 3}\noo::copy D C\n'),
'smix':(d,'C',['superclass X'])}
grp('cls',X,CA,['puts [C f]','puts [C f 1]','puts [C f 1 2]','puts [[C new] m]','set k C\nputs [$k f 1 2]','namespace eval z {puts [C f 1 2]}','proc r {} {return [C f 1 2]}\nputs [r]','puts [C f {*}{1 2}]'],ALLM,cb=cm)
CI={'no':NO,'over':(d,'C',['self method f args {return 2}']),'overb':(d,'B',['self method f args {return 2}']),'objb':(o,'B',['method f args {return 2}']),'obj':(o,'C',['method f args {return 2}']),'super':(d,'C',['superclass X']),'super2':(d,'C',['superclass Z B']),'unkb':(d,'B',['classmethod unknown {n args} {return u}']),'mixc':(d,'C',['mixin Z']),'fwd':(d,'B',['self forward f list 1']),'cm':(d,'C',['classmethod f args {return 2}']),'cmz':(d,'B',['superclass Z'])}
grp('inh',X+'oo::class create Z {classmethod f args {return z}}\noo::class create B {classmethod f {x} {return $x}}\n',CI,['puts [C f 1 2]','puts [C f]','puts [C f 1]','puts [B f 1 2]'],('create','later','computed','src','renamed','helper'),cb=['superclass B'],min_=9.0)
# B instance arity and forwards
fw=['forward m f 1','method n {x} {return $x}','forward s string length','forward me my n','method in {} {return [my m 2 3]}']
CF={'no':NO,'opt':(None,None,'proc f {a {b 2} {c 3}} {return $a$b$c}\n'),'optin':(None,None,'proc mkf {} {proc ::f args {return v}}\nmkf\n'),'opteval':(None,None,'eval {proc f args {return v}}\n'),'optsrc':(None,None,'@SRC@proc f args {return v}\n@END@'),'optvar':(None,None,'set k f\nproc $k args {return v}\n'),'optren':(None,None,'rename f g\nproc h args {return v}\nrename h f\n'),'optalias':(None,None,'rename f {}\ninterp alias {} f {} list\n'),'nsf':(None,None,'if 1 {proc f args {return v}}\n'),
'imp':(None,None,'rename f {}\nnamespace eval w {proc f args {return v}; namespace export f}\nnamespace import w::f\n'),
'meth':(d,'C',['method m args {return 2}','method n args {return 2}','method s args {return 2}']),'refwd':(d,'C',['forward m list','forward n list','forward s list']),'mix':(d,'C',['mixin W']),'super':(d,'C',['superclass W','deletemethod m n s']),'del':(d,'C',['deletemethod m n s','method unknown {n args} {return u}']),'filt':(d,'C',['method g args {return g}','filter g']),'ctor':(d,'C',['constructor {} {proc f args {return inner}}']),'ctorobj':(d,'C',['constructor {} {oo::objdefine [self] {method m args {return o}; method n args {return o}; method s args {return o}}}']),'ctormix':(d,'C',['constructor {} {oo::objdefine [self] mixin W}']),'ren':(d,'C',['renamemethod m zz','renamemethod n m']),
'path':(d,'C',['constructor {} {namespace path ::w2}']),'impc':(d,'C',['constructor {} {namespace import ::w2::*}'])}
SF='proc f {a b} {return $a$b}\nnamespace eval w2 {proc f args {return v}; namespace export *}\noo::class create W {method m args {return w}; method n args {return w}; method s args {return w}}\n'
CL=['puts [[C new] m 2 3]','puts [[C new] n]','puts [[C new] n 1 2]','puts [[C new] s a b]','puts [[C new] m 2]','puts [[C new] me 1 2]','puts [[C new] in]','set o [C new]\nputs [$o m 2 3]','set o [C new]\nputs [$o s a b]','C create o\nputs [o m 2 3]','C create o\nputs [o n]','proc r {} {return [[C new] n 1 2]}\nputs [r]','puts [[C create o] n 1 2]','puts [[C new] m {*}{2 3}]']
grp('fwd',SF,CF,CL,ALLM,cb=fw)
CO={k:(o,'$o',c) for k,c in {'meth':['method m args {return 2}','method n args {return 2}'],'fwd':['forward m list','forward n list'],'mix':['mixin W'],'class':['class W'],'filt':['method g args {return g}','filter g'],'unk':['method unknown {n args} {return u}']}.items()}
if v>=8.6:
    for k,(s,t_,c) in CO.items():
        for rk,r in routes(s,'$o',c):
            if rk in('procfix','trace','path','ns','evaltext','uplevel','interp','after','alias','late','catch','if','src','loop'):r=r.replace('::$o','$::o').replace('$o','$::o').replace('$$','$') if rk not in('alias',) else r
            r=r.replace('@LATE@','')
            for i,call in enumerate(['puts [$o m 2 3]','puts [$o n 1 2]','puts [$o n]']):add(f'obj.{k}.{rk}.{i}',SF+MAKE['create']('C',fw,C)+'set o [C new]\n'+r+call+'\n')
# C info operations, sweep; D slots, sweep
S0='proc p {} {}\noo::class create A {method m {} {}; variable x; filter m; mixin}\nA create a\n'
IC='call constructor definition definitionnamespace destructor filters forward instances methods methodtype mixins properties subclasses superclasses variables'.split()
IO='call class creationid definition filters forward isa methods methodtype mixins namespace properties variables vars'.split()
for w,ops,t_ in (('class',IC,'A'),('object',IO,'a')):
    for op in ops+[x[:-1] for x in ops]+[x[:3] for x in ops]+[x+'s' for x in ops]+['bogus','-x','']:
        for i,a in enumerate((f'{t_}',f'{t_} m','class a A')):
            if a.startswith('class') and op[:3]!='isa':continue
            op_=op or '{}';add(f'opx.{w}.{op or "empty"}.{i}',S0+f'info {w} {op_} {a}\n')
    for i,e in enumerate(['set op methods\ninfo %s $op %s'%(w,t_),f'proc ::oo::Info{w.title()}::extra x {{return e}}\nnamespace ensemble configure ::oo::Info{w.title()} -map [dict merge [namespace ensemble configure ::oo::Info{w.title()} -map] {{extra ::oo::Info{w.title()}::extra}}]\nputs [info {w} extra {t_}]',f'set k oo::Info{w.title()}\nnamespace ensemble configure $k -map [dict merge [namespace ensemble configure $k -map] {{extra list}}]\nputs [info {w} extra {t_}]',f'namespace ensemble configure [dict get [namespace ensemble configure info -map] {w}] -unknown {{apply {{args {{return list}}}}}}\nputs [info {w} extra {t_}]',
      f'set m [namespace ensemble configure info -map]\ndict set m {w} list\nnamespace ensemble configure info -map $m\nputs [info {w} extra {t_}]',f'rename info info0\nproc info args {{return i}}\nputs [info {w} extra {t_}]',f'proc info args {{return i}}\nputs [info {w} extra {t_}]',f'namespace eval z {{proc info args {{return i}}\nputs [info {w} extra {t_}]}}',f'namespace eval z {{namespace eval info {{proc {w} args {{return i}}; namespace export *; namespace ensemble create}}\nputs [info {w} extra {t_}]}}',
      f'interp create k\nk eval {{proc info args {{return i}}}}\nputs [k eval {{info {w} extra {t_}}}]',f'proc wr {{x}} {{info {w} $x {t_}}}\nputs [wr methods]',f'interp alias {{}} info {{}} list\nputs [info {w} extra {t_}]',f'oo::class create info {{self method {w} args {{return i}}}}\nputs [info {w} extra {t_}]']):add(f'opm.{w}.{i}',S0+e+'\n')
SL={'mixin':'M','superclass':'M','filter':'m','variable':'x'}
for s,a in SL.items():
    for op in '-append -set -clear -prepend -remove -appendifnew -bogus -app -s -cl --set -Append -'.split():
        for form,t_ in {'body':f'oo::class create A {{method m {{}} {{}}\n{s} {op} {a}}}','def':f'oo::class create A {{method m {{}} {{}}}}\noo::define A {s} {op} {a}','none':f'oo::class create A {{method m {{}} {{}}}}\noo::define A {s} {op}','two':f'oo::class create A {{method m {{}} {{}}}}\noo::define A {s} {op} {a} {a}2','obj':f'oo::class create A {{method m {{}} {{}}}}\nset o [A new]\noo::objdefine $o {s} {op} {a}','objbody':f'oo::class create A {{method m {{}} {{}}}}\nA create o\noo::objdefine o {{\n{s} {op} {a}\n}}','self':f'oo::class create A {{method m {{}} {{}}\nself {s} {op} {a}}}'}.items():add(f'slot.{s}.{op}.{form}','oo::class create M {}\noo::class create M2 {}\n'+t_+'\n')
SX={'def':'oo::define ::oo::Slot {method @ args {tailcall my -append {*}$args}\nexport @}\n','defw':'oo::define oo::Slot method @ args {tailcall my -append {*}$args}\noo::define oo::Slot export @\n','unk':'oo::define oo::Slot method unknown args {return u}\n','obj':'oo::objdefine ::oo::define::mixin {method @ args {tailcall my -append {*}$args}\nexport @}\n','proc':'proc sl c {oo::define $c {method @ args {tailcall my -append {*}$args}\nexport @}}\nsl ::oo::Slot\n','var':'set k oo::Slot\noo::define $k {method @ args {tailcall my -append {*}$args}\nexport @}\n','ns':'namespace eval oo {define Slot {method @ args {tailcall my -append {*}$args}\nexport @}}\n','src':'@SRC@oo::define ::oo::Slot {method @ args {tailcall my -append {*}$args}\nexport @}\n@END@','over':'rename ::oo::define::mixin ::oo::define::mixin0\nproc ::oo::define::mixin args {return}\n','path':'proc ::oo::define::mixin args {return}\n','ownns':'set k ::oo::define::mixin\noo::objdefine $k {method @ args {tailcall my -append {*}$args}\nexport @}\n','nsset':'namespace eval ::oo::define {rename mixin mx; proc mixin args {}}\n'}
for k,s in SX.items():
    for op in('-twice','-addx','-remove'):
        for i,t_ in enumerate([f'oo::class create A {{mixin {op} M}}\n',f'oo::class create A {{}}\noo::define A mixin {op} M\n']):add(f'slotx.{k}.{op}.{i}',s.replace('@',op)+'oo::class create M {}\n'+t_)
# E names that are no class or object
OPS=['info class methods N','info object class N','oo::copy N r','info object methods N -all','info class superclasses N','info object isa object N','info object namespace N','info object isa class N','info object isa metaclass N','info object isa typeof N ::A','info object isa mixin N ::A','info object isa typeof ::A ::N']
WAY={'proc':'proc N {} {}\n','obj':'A create N\n','class':'oo::class create N {}\n','procobj':'proc N {} {}\nrename N {}\nA create N\n','procclass':'proc N {} {}\nrename N {}\noo::class create N {}\n','procmk':'proc N {} {}\nproc mk n {rename $n {}; oo::class create $n {}}\nmk N\n','procren':'proc N {} {}\noo::class create Q {}\nproc sw {a b} {rename $b {}; rename $a $b}\nsw Q N\n','procsrc':'proc N {} {}\n@SRC@rename N {}\noo::class create N {}\n@END@','procev':'proc N {} {}\neval {rename N {}; oo::class create N {}}\n','proccomp':'proc N {} {}\nset k N\nrename $k {}\noo::class create $k {}\n','condproc':'if {[catch {package require nosuch}]} {oo::class create N {}} else {proc N {} {}}\n','condproc2':'if {![info exists zz]} {oo::class create N {}} else {proc N {} {}}\n','procif':'proc N {} {}\nif {[info exists tcl_version]} {rename N {}; oo::class create N {}}\n',
'meta':'oo::class create M {superclass oo::class}\nM create N\n','metaproc':'oo::class create M {superclass oo::class}\nproc mk n {M create $n}\nmk ::N\n','toclass':'A create N\noo::objdefine N class oo::class\n','objmk':'A create N\nN destroy\noo::class create N {}\n','objmkp':'A create N\nproc mk n {$n destroy; uplevel 1 [list oo::class create $n {}]}\nmk N\n','own':'oo::class create F {self method create {n args} {oo::class create ::$n {}}}\nF create N\n','ownnew':'oo::class create F {self method make {n} {oo::class create ::$n {}}}\nF make N\n','unkobj':'oo::class create F {self method unknown {n args} {oo::class create ::$n {}}}\nF N\n','aliasobj':'A create Q\ninterp alias {} N {} Q\n','import':'namespace eval w {oo::class create N {}; namespace export N}\nnamespace import w::N\n','importover':'proc N {} {}\nnamespace eval w {oo::class create N {}; namespace export N}\nnamespace import -force w::N\n','procns':'proc N {} {}\nnamespace eval z {oo::class create N {}}\nnamespace eval z ','procns2':'namespace eval z {proc N {} {}}\noo::class create N {}\n','objself':'A create N\noo::objdefine N method m {} {}\n','procowns':'proc Q {} {oo::class create ::N {}}\nproc N {} {rename N {}; Q}\nN\n','trace':'proc N {} {}\nproc tr args {catch {oo::class create ::N {}}}\ntrace add command N delete tr\nrename N {}\nafter 1\n','loop':'proc N {} {}\nforeach n {N O} {catch {rename $n {}}; oo::class create $n {}}\n','destroyctor':'oo::class create H {constructor {} {oo::class create ::N {}}}\nH new\n','procclean':'proc N {} {}\nnamespace eval :: {rename N {}; oo::class create N {}}\n','pkgtry':'proc N {} {}\ntry {rename N {}; oo::class create N {}} finally {}\n','sw':'proc N {} {}\nswitch 1 {1 {rename N {}; oo::class create N {}}}\n','while':'proc N {} {}\nwhile 1 {rename N {}; oo::class create N {}; break}\n','interp':'proc N {} {}\ninterp eval {} {rename N {}; oo::class create N {}}\n','apply':'proc N {} {}\napply {{} {rename ::N {}; oo::class create ::N {}}}\n','tcl':'proc N {} {}\nrename N {}\nset cmd [list oo::class create N]\n{*}$cmd {}\n'}
for k,w in WAY.items():
    for i,x in enumerate(OPS):
        x=x if k!='procns' else '{'+x+'}'
        add(f'name.{k}.{i}','oo::class create A {}\n'+w+x+'\n')
        if k!='procns':
            add(f'namecond.{k}.{i}','oo::class create A {}\n'+w+'if {[info object isa object N]} {'+x+'}\n');add(f'nameproc.{k}.{i}','oo::class create A {}\n'+w+'proc r {} {'+x+'}\nr\n');add(f'nameearly.{k}.{i}','oo::class create A {}\nproc r {} {'+x+'}\n'+w+'r\n');add(f'nameand.{k}.{i}','oo::class create A {}\n'+w+'if {[info commands N] ne "" && [info object isa class N]} {\n'+x+'\n}\n');add(f'nameret.{k}.{i}','oo::class create A {}\n'+w+'if {![info object isa object N]} {exit}\n'+x+'\n')
# F singleton
CS={'no':NO,'selfexp':(d,'S',['self export create']),'objexp':(o,'S',['export create']),'classm':(d,'S',['classmethod create n {return $n}']),'selfm':(d,'S',['self method create n {return $n}']),'objm':(o,'S',['method create n {return $n}']),'fwd':(o,'S',['forward create list']),'mix':(o,'S',['mixin X']),'unk':(o,'S',['method unknown {n args} {return u}']),'metaexp':(d,'oo::singleton',['export create']),'metam':(d,'oo::singleton',['method create n {return m}','export create']),'chg':(o,'S',['class oo::class']),'metaunk':(d,'oo::singleton',['method unknown {n args} {return u}']),'super':(d,'S',['superclass Cr']),'destroy':(None,None,'S destroy\noo::class create S {}\n'),'sub':(None,None,'oo::class create Q {superclass S}\nrename S S0\nrename Q S\n')}
grp('sing','oo::class create X {method create n {return x}}\noo::class create Cr {classmethod create n {return c}}\n',CS,['S create x','S new','puts [S create x]','namespace eval z {S create x}','set k S\n$k create x'],('create','later','computed','src','renamed','helper','ns','if','twice'),n='S',cb=['method m {} {return m}'],m='oo::singleton',min_=9.0)
# G helpers
HB={'cb':'{*}[callback h 1]','mm':'{*}[mymethod h 1]','link':'link h; h 1','link2':'link {a h}; a 1','my':'myclass c 1','cbuse':'set z [callback h 1]; {*}$z'}
CH={'no':NO,'have':(d,'C',['method h x {return h}','self method c x {return c}']),'priv':(d,'C',['method H x {return h}','unexport h','method h x {return h}','classmethod c x {return c}']),'cls':(d,'C',['classmethod c x {return c}','forward h list']),'obj':(o,'C',['method c x {return c}']),'mix':(d,'C',['mixin W']),'smix':(d,'C',['superclass W']),'unk':(d,'C',['method unknown {n args} {return u}','self method unknown {n args} {return u}']),'selfmix':(d,'C',['self mixin W']),'ctor':(d,'C',['constructor {} {oo::objdefine [self] {method h x {return h}}; oo::objdefine [self class] method c x {return c}}']),'ctormix':(d,'C',['constructor {} {oo::objdefine [self] mixin W; oo::objdefine C mixin W}']),'proch':(None,None,'proc add c {oo::define $c method h x {return h}; oo::objdefine $c method c x {return c}}\nadd C\n'),'privm':(d,'C',['private method h x {return h}','self {method c x {return c}}'])}
for hk,h in HB.items():
    for ex,pre in {'':'','own':'proc callback {n args} {return [list list $n]}\nproc mymethod {n args} {return [list list $n]}\nproc link args {proc ::h x {}; proc ::a x {}}\nproc myclass args {return mine}\n','hown':'namespace eval oo::Helpers {proc callback {n args} {return [list list $n]}\nproc mymethod {n args} {return [list list $n]}\nproc link args {proc ::h x {}; proc ::a x {}}\nproc myclass args {return mine}}\n'}.items():
        if v<9 and not ex:continue
        grp(f'help{hk}{ex}',pre+'oo::class create W {method h x {return h}; method c x {return c}; classmethod c x {return w}}\n' if v>=9 else pre+'oo::class create W {method h x {return h}; method c x {return c}}\n',CH,['puts [[C new] m]'] if ex else ['puts [[C new] m]','oo::class create E {superclass C; method h x {return e}; self method c x {return e}}\nputs [[E new] m]','oo::class create E {superclass C}\nputs [[E new] m]','set o [C new]\noo::objdefine $o {method h x {return e}}\nputs [$o m]','foreach n {E F} {oo::class create $n {superclass C; method h x {return e}; self method c x {return e}}}\nputs [[E new] m]','@SRC@oo::class create E {superclass C; method h x {return e}; self method c x {return e}}\n@END@puts [[E new] m]','oo::class create E {method h x {return e}; self method c x {return e}}\noo::define E mixin C\nputs [[E new] m]','proc sub {n b} {oo::class create $n $b}\nsub E {superclass C; method h x {return e}; self method c x {return e}}\nputs [[E new] m]'],('create','later','computed') if not ex else ('create',),cb=[f'method m {{}} {{{h}}}'])

# K: the three kinds kept for 2.2.8 (409ee486f4)
KS={'src':'@SRC@oo::define oo::Slot {method -zz args {tailcall my -append {*}$args}\nexport -zz}\n@END@','nsproc':'namespace eval ::oo::define {proc mixin args {}}\n','nsproc2':'namespace eval oo {namespace eval define {rename mixin mx; proc mixin args {}}}\n','var':'set n ::oo::define\nproc ${n}::mixin args {}\n','cls':'oo::define [info object class ::oo::define::mixin] {method -zz args {}\nexport -zz}\n','split':'set s ::oo::S\nappend s lot\noo::define $s {method -zz args {}\nexport -zz}\n','wrap':'proc def {c b} {namespace eval ::my {proc mixin args {}}; namespace eval ::my $b}\n','childns':'interp create k\nk eval {proc x {} {}}\n','unknown':'proc unknown args {return}\n','rendef':'rename oo::define od\nproc oo::define args {}\n','classproc':'rename oo::class oc\nproc oo::class args {}\n'}
for k,x in KS.items():
    for i,t_ in enumerate(['oo::class create A {mixin -zz M}\n','oo::class create A {}\noo::define A mixin -zz M\n','oo::class create A {}\noo::define A {mixin -zz M}\n','oo::class create A {}\nA create a\noo::objdefine a mixin -zz M\n','oo::class create A {}\noo::define A self mixin -zz M\n','catch {oo::class create A {mixin -zz M}}\n','oo::class create A {}\ncatch {oo::define A mixin -zz M}\n','oo::class create A {}\nif {[catch {oo::define A mixin -zz M}]} {oo::define A mixin M}\n','def A {mixin -zz M}\n','if 0 {oo::class create A {mixin -zz M}}\n','proc later {} {oo::class create A {mixin -zz M}}\n','oo::class create A {method z {} {oo::define A mixin -zz M}}\n']):add(f'kslot.{k}.{i}','oo::class create M {}\n'+x+t_)
for i,t_ in enumerate(['variable -x','filter -m','superclass -zz','mixin - M','mixin -append -zz','filter -append -m','variable -append -x','variable -set -x -y','mixin {*}-append M','mixin {-append} M','mixin "-append" M','mixin \\-append M','mixin -\\\n M','variable x -y','filter m -n','export -zz','method -zz {} {}','forward -zz list','unexport -zz','property -zz','property z -get {return 1}','classmethod -zz {} {}','private variable -x','private {variable -x}','self variable -x','self filter -m','mixin -appendifnew M','mixin -prepend M','superclass -prepend M']):add(f'kform.{i}','oo::class create M {}\noo::class create A {method m {} {}\nmethod -m {} {}\n'+t_+'}\n');add(f'kformd.{i}','oo::class create M {}\noo::class create A {method m {} {}\nmethod -m {} {}}\noo::define A '+t_+'\n');add(f'kformc.{i}','oo::class create M {}\noo::class create A {method m {} {}\nmethod -m {} {}}\nputs [catch {oo::define A '+t_+'}]\n')
KI={'':'','src':'@SRC@set c [dict get [namespace ensemble configure info -map] class]\nnamespace ensemble configure $c -map [dict merge [namespace ensemble configure $c -map] {extra list}]\n@END@','proc':'proc info args {return i}\n','import':'namespace eval w {proc info args {return i}; namespace export info}\nnamespace import -force w::info\n','alias':'rename info i0\ninterp alias {} info {} list\n','ns':'namespace eval z {proc info args {return i}}\n','path':'namespace eval w {proc info args {return i}}\nnamespace eval z {namespace path ::w}\n','srcproc':'@SRC@rename info i0\nproc info args {return i}\n@END@','obj':'rename info i0\noo::class create I {method class args {return i}\nmethod object args {return i}}\nI create info\n','trace':'proc tr args {return -code return 1}\n','child':'interp create k\nk eval {proc info args {return i}}\n','unk':'proc unk args {return list}\n'}
for k,x in KI.items():
    for w in('class','object','cl','obj'):
        for i,t_ in enumerate([f'puts [info {w} extra A]',f'namespace eval z {{puts [info {w} extra A]}}',f'proc r {{}} {{info {w} extra A}}\nputs [r]',f'k eval {{info {w} extra A}}',f'puts [catch {{info {w} extra A}}]',f'if 0 {{info {w} extra A}}',f'set x {{info {w} extra A}}',f'oo::class create B {{method info args {{return i}}\nmethod m {{}} {{my info {w} extra A}}}}\nputs [[B new] m]',f'set info list\nputs [$info {w} extra A]',f'oo::class create B {{constructor {{}} {{proc info args {{return i}}}}\nmethod m {{}} {{info {w} extra A}}}}\nputs [[B new] m]',f'namespace eval z {{proc r {{}} {{info {w} extra A}}}}\nputs [z::r]',f'puts [info {w} methods A]',f'puts [info {w} meth A]']):add(f'kinfo.{k or "none"}.{w}.{i}','oo::class create A {method m {} {}}\n'+x+t_+'\n')
SF_={'w':'oo::class create C {}\noo::define C self forward @ list 1\n','b':'oo::class create C {self forward @ list 1}\n','bb':'oo::class create C {self {forward @ list 1}}\n','un':'oo::class create C {self forward @ list 1\nself unexport @}\n','ex':'oo::class create C {self forward @ list 1\nself export @}\n','del':'oo::class create C {self forward @ list 1\nself deletemethod @}\n','delw':'oo::class create C {self forward @ list 1}\noo::define C self deletemethod @\n','delo':'oo::class create C {self forward @ list 1}\noo::objdefine C deletemethod @\n','ren':'oo::class create C {self forward @ list 1\nself renamemethod @ q}\n','ren2':'oo::class create C {self forward q list 1\nself renamemethod q @}\n','inst':'oo::class create C {forward @ list 1}\n','of':'oo::class create C {}\noo::objdefine C forward @ list 1\n','my':'oo::class create C {self forward @ list 1\nself method go {} {my @ 2}\nmethod k {} {my @ 2}\nmethod kk {} {[self class] @ 2}}\n','nosuch':'oo::class create C {self forward @ nosuchcmd}\n','redo':'oo::class create C {self forward @ list 1}\nC destroy\noo::class create C {}\n','both':'oo::class create C {self forward @ list 1\nself method @ x {return $x}}\n','both2':'oo::class create C {self method @ x {return $x}\nself forward @ list 1}\n','new':'oo::class create C {self forward new list 1\nself forward @ my create}\n','self':'oo::class create C {self forward @ self}\n'}
for k,x in SF_.items():
    for n_ in('f','F'):
        for i,t_ in enumerate(['puts [C @]','puts [C @ 1 2]','puts [[C new] @ 1]','oo::class create D {superclass C}\nputs [D @ 1]','puts [C go]','puts [[C new] k]','puts [[C new] kk]','C create o\nputs [o @ 1]','set o [C new]\nputs [$o @ 1]','oo::copy C E\nputs [E @ 1]','puts [C q]','rename C E\nputs [E @ 1]','namespace eval z {puts [C @ 1]}']):add(f'ksf.{k}.{n_}.{i}',(x+t_+'\n').replace('@',n_))
if __name__=='__main__':
    K=[k for k in P if re.search(os.environ.get('ONLY',''),k)];n=int(os.environ.get('N','0'))
    if n and n<len(K):K=sorted(random.Random(int(os.environ.get('SEED','1'))).sample(K,n))
    shutil.rmtree(D,ignore_errors=True);J=int(os.environ.get('J','4'))
    for k in K:
        t=P[k];os.makedirs(f'{D}/{k}');s=re.search(r'@SRC@(.*?)@END@',t,re.S);i=0
        while m:=re.search(r'@SRC@(.*?)@END@',t,re.S):
            i+=1;open(f'{D}/{k}/inc{i}.tcl','w').write(m[1]);t=t[:m.start()]+f'source [file join [file dirname [info script]] inc{i}.tcl]\n'+t[m.end():]
        P[k]=t;open(f'{D}/{k}/main.tcl','w').write(t)
    drv=f'{D}/drv.tcl';open(drv,'w').write('foreach d [split [read stdin] \\n] {if {$d eq {}} continue\ninterp create i\ni alias exit error exited\ninterp limit i time -seconds [expr {[clock seconds]+8}]\nset f $d/main.tcl\nset r [catch {i eval [list source $f]} m]\nset e {}\nif {$r} {set e [i eval {set errorInfo}]}\nputs "@@$r"\nputs [string map [list \\n \\\\n] $e]\ncatch {interp delete i}}\n')
    def truth(ks):
        r=subprocess.run([T,drv],input='\n'.join(f'{D}/{k}' for k in ks),capture_output=True,text=True,timeout=300)
        o=re.findall(r'^@@(\d)\n(.*)$',r.stdout,re.M);assert len(o)==len(ks),(len(o),len(ks),r.stderr[:300],r.stdout[-300:]);return o
    def diag(a):
        b,ks=a;r=subprocess.run([f'/home/user/bin/tcl-{b}','diag','--json','--dialect','tcl'+V]+[f'{D}/{k}/main.tcl' for k in ks],capture_output=True,text=True)
        assert r.stdout.strip(),r.stderr[:400];return r.stdout
    L=[K[i:i+150] for i in range(0,len(K),150)]
    if os.environ.get('RAW'):print(diag((B[0],K[:1])));sys.exit()
    with ThreadPoolExecutor(J) as e:
        W=dict(zip(K,[x for l in e.map(truth,L) for x in l]));R={}
        for b in B:
            R[b]={k:set() for k in K}
            KK=K if b==B[0] or os.environ.get('LOST') else [k for k in K if R[B[0]][k]]   # the old build only where the new one reports
            for out in e.map(diag,[(b,KK[i:i+150]) for i in range(0,len(KK),150)]):
                for f in json.loads(out)['files'] if isinstance(json.loads(out),dict) else json.loads(out):
                    k=f['path' if 'path' in f else 'file'].split('/')[-2]
                    for x in f['diagnostics']:
                        if x['code'] in CODES:
                            ln=x.get('line') or x['range']['start']['line']+1
                            R[b][k].add((x['code'],ln,x['message'][:110]))
    ok=sum(W[k][0]=='0' for k in K);print(V,len(K),'programs, run without error',ok)
    c=collections.Counter();bad=[];els=[];hit=collections.Counter()
    for k in K:
        new=R[B[0]][k]-(R[B[1]][k] if len(B)>1 else set())
        if len(B)>1 and W[k][0]!='0' and R[B[1]][k]-R[B[0]][k]:c['lost']+=1;els.append(('LOST',k,sorted(R[B[1]][k]-R[B[0]][k]),W[k][1][:120]))
        if not new:c['no new, '+('runs' if W[k][0]=='0' else 'fails')]+=1;continue
        if W[k][0]=='0':c['FALSE']+=1;bad.append((k,sorted(new)));continue
        m=re.findall(r'\(file "[^"]*main.tcl" line (\d+)\)',W[k][1]);ln=int(m[0]) if m else 0
        for x in new:hit[x[0]]+=1
        c['right']+=any(x[1]<=ln+1 for x in new)
        # the text of the error must fit the code
        fit={'E002':'wrong # args','E003':'wrong # args','W308':'unknown method|invalid command|cannot|must be','W161':'does not refer|is not a class|not a class','W001':'unknown or ambiguous|unknown subcommand','W315':'.'}
        for x in new:
            if x[0] in fit and not re.search(fit[x[0]],W[k][1].split('\\n')[0]):c['OTHER ERROR']+=1;els.append(('OTHER',k,x,W[k][1][:160]))
    print(dict(c),dict(hit))
    fam=collections.Counter(re.sub(r'\.\d+$','',k) if k[:4]!='name' else k for k,_ in bad);print('FALSE by form',len(fam));
    for k,r in bad[:int(os.environ.get('SHOW','40'))]:print('FALSE',k,r)
    for x in els[:int(os.environ.get('SHOW','40'))]:print(*x)
    old=[k for k in K if W[k][0]=='0' and len(B)>1 and R[B[1]][k]];print('false on the old build too',len(old),dict(collections.Counter(k.split('.')[0]+':'+x[0] for k in old for x in R[B[1]][k]).most_common(12)))
