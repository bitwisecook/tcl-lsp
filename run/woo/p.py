# p.py V new old...: TclOO programs for W127, W159, W160 and W315 (#3619). Every program that tclsh runs without an error must have none of the four.
# Each template is written with every way FORMS to make its classes. SHARE=i/n takes a part, ONLY=regex some templates.
import sys,os,re,subprocess,collections
from concurrent.futures import ThreadPoolExecutor
V,*B=sys.argv[1:];v=float(V);os.makedirs('t',exist_ok=True);CODES=('W127','W159','W160','W315')
def ow(n,b,d='oo::define'):return ''.join(f'{d} {n} {c}\n' for c in b)
br=lambda b:'{\n'+''.join('    '+c+'\n' for c in b)+'}'
FORMS={ # name, commands of the body, metaclass
'create':lambda n,b,m:f'{m} create {n} {br(b)}\n',
'late':lambda n,b,m:f'{m} create {n}\noo::define {n} {br(b)}\n',
'words':lambda n,b,m:f'{m} create {n}\n'+ow(n,b),
'helper':lambda n,b,m:f'proc mk{n} {{name body}} {{ {m} create $name $body }}\nmk{n} {n} {br(b)}\n',
'helperlate':lambda n,b,m:f'{m} create {n}\nproc ext{n} {{name body}} {{ oo::define $name $body }}\next{n} {n} {br(b)}\n',
'loop':lambda n,b,m:f'foreach c{n} {{{n} {n}x}} {{\n{m} create $c{n} {br(b)}\n}}\n',
'ns':lambda n,b,m:f'namespace eval ::q {{\n{m} create ::{n} {br(b)}\n}}\n',
'eval':lambda n,b,m:f'eval [list {m} create {n} {br(b)}]\n',
'proc':lambda n,b,m:f'proc init{n} {{}} {{\n{m} create ::{n} {br(b)}\n}}\ninit{n}\n',
'if':lambda n,b,m:f'if {{[info commands ::{n}] eq ""}} {{\n{m} create {n} {br(b)}\n}}\n',
'renamed':lambda n,b,m:f'{m} create {n}0 {br(b)}\nrename {n}0 {n}\n',
'alias':lambda n,b,m:f'interp alias {{}} def{n} {{}} oo::define {n}\n{m} create {n}\ndef{n} {br(b)}\n',
'path':lambda n,b,m:f'namespace eval ::r {{\nnamespace path ::oo\n{m.split("::")[-1]} create ::{n}\ndefine ::{n} {br(b)}\n}}\n',
'src':lambda n,b,m:f'source [file join [file dirname [info script]] @INC@]\n',
'srclate':lambda n,b,m:f'{m} create {n}\nsource [file join [file dirname [info script]] @INC@]\n',
}
INC={'src':lambda n,b,m:f'{m} create {n} {br(b)}\n','srclate':lambda n,b,m:f'oo::define {n} {br(b)}\n'}
O='oo::class'
# a template: list of ('N', [commands]) or ('N', [commands], metaclass) for classes, strings for other code
T={}
def t(k,*p,min=8.6):
    if v>=min:T[k]=p
N='method m {} {return n[next]}';M='method m {} {return m}';NA='method m args {return n[next {*}$args]}'
# W159
t('nx.super',('A',[M]),('K',['superclass A',N]),'puts [[K new] m]')
t('nx.grand',('A',[M]),('J',['superclass A']),('K',['superclass J',N]),'puts [[K new] m]')
t('nx.multi',('A',['method z {} {}']),('J',[M]),('K',['superclass A J',N]),'puts [[K new] m]')
t('nx.latesuper',('A',[M]),('K',[N]),'oo::define K superclass A\nputs [[K new] m]')
t('nx.mixin',('X',[N]),('K',[M,'mixin X']),'puts [[K new] m]')
t('nx.mixinlate',('X',[N]),('K',[M]),'oo::define K mixin X\nputs [[K new] m]')
t('nx.mixinobj',('X',[N]),('K',[M]),'set o [K new]\noo::objdefine $o mixin X\nputs [$o m]')
t('nx.mixinobjbody',('X',[N]),('K',[M]),'K create o\noo::objdefine o {\n    mixin X\n}\nputs [o m]')
t('nx.mixinself',('X',[N]),('K',[M,'constructor {} {oo::objdefine [self] mixin X}']),'puts [[K new] m]')
t('nx.mixinvar',('X',[N]),('K',[M]),'set o [K new]\nset w mixin\noo::objdefine $o $w X\nputs [$o m]')
t('nx.mixin2',('X',[N]),('Y',[M]),('K',['mixin X Y']),'puts [[K new] m]')
t('nx.mixinsup',('Y',[M]),('X',['superclass Y',N]),('K',['mixin X']),'puts [[K new] m]')
t('nx.mixinappend',('X',[N]),('K',[M]),'oo::define K mixin -append X\nputs [[K new] m]')
t('nx.mixinunknown',('X',['method unknown {n args} {if {$n eq "zz"} {return u}; next $n {*}$args}']),('K',['mixin X',M]),'puts [[K new] zz]')
t('nx.unknown',('K',['method unknown {n args} {if {[string match z* $n]} {return u}; next $n {*}$args}']),'puts [[K new] zz]\nputs [catch {[K new] yy}]')
t('nx.filter',('K',[M,'method f args {return f[next {*}$args]}','filter f']),'puts [[K new] m]')
t('nx.filterobj',('K',[M,'method f args {return f[next {*}$args]}']),'set o [K new]\noo::objdefine $o filter f\nputs [$o m]')
t('nx.filtersub',('A',['method f args {return f[next {*}$args]}']),('K',['superclass A',M,'filter f']),'puts [[K new] m]')
t('nx.filtermixin',('X',['method f args {return f[next {*}$args]}','filter f']),('K',[M,'mixin X']),'puts [[K new] m]')
t('nx.filterctor',('K',[M,'method f args {return f[next {*}$args]}','constructor {} {oo::objdefine [self] filter f}']),'puts [[K new] m]')
t('nx.filterobjmethod',('K',[M]),'set o [K new]\noo::objdefine $o {\n    method f args {return f[next {*}$args]}\n    filter f\n}\nputs [$o m]')
t('nx.objmethod',('K',[M]),'set o [K new]\noo::objdefine $o method m {} {return n[next]}\nputs [$o m]')
t('nx.objmethodbody',('K',[M]),'K create o\noo::objdefine o {\n    method m {} {return n[next]}\n}\nputs [o m]')
t('nx.objmethodnew',('K',[M]),'oo::objdefine [set o [K new]] method m {} {return n[next]}\nputs [$o m]')
t('nx.objproc',('K',[M]),'proc wrap o {oo::objdefine $o method m {} {return n[next]}}\nset o [K new]\nwrap $o\nputs [$o m]')
t('nx.objproc2',('K',[M]),('L',[M]),'proc wrap o {oo::objdefine $o method m {} {return n[next]}}\nforeach c {K L} {set o [$c new]; wrap $o; puts [$o m]}')
t('nx.ctor',('K',['constructor {} {next; variable x 1}',M]),'puts [[K new] m]')
t('nx.ctorargs',('A',['constructor {a} {puts $a}']),('K',['superclass A','constructor args {next {*}$args}']),'K new 3')
t('nx.ctormixin',('X',['constructor args {next {*}$args; puts x}']),('K',['constructor {a} {puts $a}','mixin X']),'K new 3')
t('nx.dtor',('K',['destructor {puts d; next}']),'[K new] destroy')
t('nx.destroy',('K',['method destroy {} {puts bye; next}']),'[K new] destroy')
t('nx.cloned',('K',['method <cloned> o {next $o; puts cl}']),'oo::copy [K new]')
t('nx.eval',('K',['method eval args {next {*}$args}','export eval']),'puts [[K new] eval {set y 1}]')
t('nx.varname',('K',['method varname n {next $n}','export varname']),'puts [string match *y [[K new] varname y]]')
t('nx.selfnext',('K',['method m {} {if {[llength [self next]]} {return n[next]}; return m}']),'puts [[K new] m]')
t('nx.selfnext2',('K',['method m {} {if {[self next] ne ""} {next} else {return m}}']),'puts [[K new] m]')
t('nx.catch',('K',['method m {} {catch {next}; return m}']),'puts [[K new] m]')
t('nx.try',('K',['method m {} {try {next} on error {} {return m}}']),'puts [[K new] m]')
t('nx.uncalled',('K',['method m {} {return m}','method abstract {} {if {0} {next}}']),'puts [[K new] m]')
t('nx.nextto',('A',[M]),('K',['superclass A','method m {} {return n[nextto A]}']),'puts [[K new] m]')
t('nx.nexttomixin',('X',['method m {} {return n[nextto K]}']),('K',[M,'mixin X']),'puts [[K new] m]')
t('nx.forward',('A',['forward m list fw']),('K',['superclass A',N]),'puts [[K new] m]')
t('nx.renamed',('A',['method k {} {return m}','renamemethod k m']),('K',['superclass A',N]),'puts [[K new] m]')
t('nx.renamednext',('A',[M]),('K',['superclass A','method k {} {return n[next]}','renamemethod k m']),'puts [[K new] m]')
t('nx.superlaterdef',('A',['method z {} {}']),('K',['superclass A',N]),'oo::define A method m {} {return m}\nputs [[K new] m]')
t('nx.superloopdef',('A',['method z {} {}']),('K',['superclass A','method p {} {return n[next]}','method q {} {return n[next]}']),'foreach w {p q} {oo::define A method $w {} {return m}}\nputs [[K new] p][[K new] q]')
t('nx.superproc',('A',['method z {} {}']),('K',['superclass A',N]),'proc add {c n} {oo::define $c method $n {} {return m}}\nadd A m\nputs [[K new] m]')
t('nx.classself',('A',['self method make {} {return a}']),('K',['superclass A','self method make {} {return k}']),'puts [K make]')
t('nx.selfcreate',('K',['self method create {n args} {puts $n; next $n {*}$args}',M]),'puts [[K create o] m]')
t('nx.selfnew',('K',['self method new args {puts new; next {*}$args}',M]),'puts [[K new] m]')
t('nx.selfunknown',('K',['self method unknown {n args} {if {$n eq "zz"} {return u}; next $n {*}$args}']),'puts [K zz]')
t('nx.meta',('Me',['superclass oo::class','method new args {puts n; next {*}$args}','method create args {puts c; next {*}$args}']),('K',[M],'Me'),'puts [[K new] m]')
t('nx.metactor',('Me',['superclass oo::class','constructor {{b {}}} {puts mc; next $b}']),('K',[M],'Me'),'puts [[K new] m]')
t('nx.changeclass',('A',[M]),('J',['method z {} {}']),('K',['superclass J','method z {} {next}']),'set o [J new]\noo::objdefine $o class K\n$o z\nputs ok')
t('nx.dynsuper',('A',[M]),('K',[N]),'set s A\noo::define K superclass $s\nputs [[K new] m]')
t('nx.dynsuperin',('A',[M]),'set s A\noo::class create K "superclass $s; method m {} {return n\\[next\\]}"\nputs [[K new] m]')
t('nx.uplevel',('A',['method m {} {uplevel 1 {set z 1}; return m}']),('K',['superclass A',N]),'puts [[K new] m]')
t('nx.tailcall',('A',[M]),('K',['superclass A','method m {} {tailcall next}']),'puts [[K new] m]')
t('nx.lambda',('A',[M]),('K',['superclass A','method m {} {foreach i {1 2} {append r [next]}; return $r}']),'puts [[K new] m]')
t('nx.ownproc',('K',['method z {} {return [q]}']),'proc next {} {return own}\nproc q {} {next}\nputs [[K new] z]')
t('nx.classmethod',('A',['classmethod mk {} {return a}']),('K',['superclass A','classmethod mk {} {return k[next]}']),'puts [K mk]',min=9)
t('nx.private',('A',[M]),('K',['superclass A','private method p {} {return p}',N]),'puts [[K new] m]',min=9)
t('nx.abstract',('A',[M],'oo::abstract'),('K',['superclass A',N]),'puts [[K new] m]',min=9)
t('nx.singleton',('A',[M]),('K',['superclass A',N],'oo::singleton'),'puts [[K new] m]',min=9)
t('nx.configure',('K',['property a','method configure args {puts c; next {*}$args}'],'oo::configurable'),'puts [[K new] configure -a 1]',min=9)
# W160
t('nm.twice',('K',[M]),'K create o\nK create p\nputs [o m][p m]')
t('nm.destroy',('K',[M]),'K create o\no destroy\nK create o\nputs [o m]')
t('nm.rename',('K',[M]),'K create o\nrename o p\nK create o\nputs [o m][p m]')
t('nm.renamedel',('K',[M]),'K create o\nrename o {}\nK create o\nputs [o m]')
t('nm.destroyvar',('K',[M]),'set o [K create o]\n$o destroy\nK create o\nputs [o m]')
t('nm.selfdestroy',('K',[M,'method done {} {my destroy}']),'K create o\no done\nK create o\nputs [o m]')
t('nm.selfdestroy2',('K',[M,'method done {} {[self] destroy}']),'K create o\no done\nK create o\nputs [o m]')
t('nm.classdestroy',('K',[M]),'K create o\nK destroy\noo::class create K {method m {} {return k2}}\nK create o\nputs [o m]')
t('nm.superdestroy',('A',[M]),('K',['superclass A']),'A destroy\noo::class create K {method m {} {return k2}}\nputs [[K new] m]')
t('nm.nsdelete',('K',[M]),'namespace eval w {K create o}\nnamespace delete w\nnamespace eval w {K create o}\nputs [w::o m]')
t('nm.nsdiff',('K',[M]),'namespace eval w {K create o}\nK create o\nputs [w::o m][o m]')
t('nm.nsclass',('K',[M]),'namespace eval w {oo::class create K {method m {} {return w}}; K create o}\nputs [w::o m]')
t('nm.branch',('K',[M]),'if {[clock seconds] > 5} {K create o} else {K create o}\nputs [o m]')
t('nm.switch',('K',[M]),'switch [info patchlevel] {8 {K create o} default {K create o}}\nputs [o m]')
t('nm.loopdestroy',('K',[M]),'foreach i {1 2} {K create o; puts [o m]; o destroy}')
t('nm.loopdestroyproc',('K',[M]),'proc go {} {K create o; puts [o m]; o destroy}\ngo\ngo')
t('nm.procfree',('K',[M]),'proc free n {$n destroy}\nK create o\nfree o\nK create o\nputs [o m]')
t('nm.procclean',('K',[M]),'proc clean {} {foreach o [info class instances K] {$o destroy}}\nK create o\nclean\nK create o\nputs [o m]')
t('nm.catchdestroy',('K',[M]),'K create o\ncatch {o destroy}\nK create o\nputs [o m]')
t('nm.guard',('K',[M]),'K create o\nif {[info commands o] eq ""} {K create o}\nputs [o m]')
t('nm.guard2',('K',[M]),'K create o\nif {![info object isa object o]} {K create o}\nputs [o m]')
t('nm.try',('K',[M]),'K create o\ntry {K create o} on error {} {puts taken}\nputs [o m]')
t('nm.catch',('K',[M]),'K create o\nputs [catch {K create o}]\nputs [o m]')
t('nm.interp',('K',[M]),'K create o\ninterp create i\ni eval {oo::class create K {method m {} {return i}}; K create o; puts [o m]}\nputs [o m]')
t('nm.after',('K',[M]),'K create o\nafter 1 {o destroy; set d 1}\nvwait d\nK create o\nputs [o m]')
t('nm.trace',('K',[M]),'K create o\ntrace add variable tv write {apply {args {o destroy}}}\nset tv 1\nK create o\nputs [o m]')
t('nm.copy',('K',[M]),'K create o\noo::copy o p\np destroy\noo::copy o p\nputs [p m]')
t('nm.copydestroy',('K',[M]),'K create o\no destroy\nK create p\noo::copy p o\nputs [o m]')
t('nm.dtor',('K',[M,'destructor {catch {b destroy}}']),'K create b\nK create o\no destroy\nK create b\nputs [b m]')
t('nm.evalrename',('K',[M]),'K create o\neval {rename o old}\nK create o\nputs [o m]')
t('nm.upd',('K',[M]),'foreach n {a b a} {catch {$n destroy}; K create $n}\nputs [a m]')
t('nm.redefine',('K',[M]),'K destroy\noo::class create K {method m {} {return k2}}\nputs [[K new] m]')
t('nm.newname',('K',[M]),'set i 0\nK create o[incr i]\nK create o[incr i]\nputs [o1 m][o2 m]')
t('nm.procname',('K',[M]),'proc x {} {}\nrename x {}\nK create x\nputs [x m]')
t('nm.owndestroymethod',('K',[M,'method destroy {} {puts d; next}']),'K create o\no destroy\nK create o\nputs [o m]')
t('nm.createproc',('K',[M]),'proc mk n {return [K create $n]}\nmk a\nmk b\nputs [a m]')
t('nm.coro',('K',[M]),'proc c {} {K create o; yield; o destroy}\ncoroutine co c\nco\nK create o\nputs [o m]')
t('nm.selfmethodfree',('K',[M,'self method reset {} {foreach o [info class instances [self]] {$o destroy}}']),'K create o\nK reset\nK create o\nputs [o m]')
t('nm.objns',('K',[M,'constructor {} {K2 create h}','method h {} {return [h m]}'],),('K2',[M]),'puts [[K new] h][[K new] h]')
t('nm.oocreateinctor',('K2',[M]),('K',['constructor {} {K2 create h}','method m {} {return [h m]}']),'K create a\nK create b\nputs [a m][b m]')
# W315
t('df.all',('A',[M]),('K',['superclass A','variable x y','constructor {} {}','destructor {}','method Hid {} {return h}','export Hid','method z {} {}','unexport z','forward f list 1','deletemethod z','renamemethod f g','filter','mixin']),'puts [[K new] Hid]')
t('df.abbrev',('K',['meth m {} {return m}','constr {} {}','destr {}','var x']),'puts [[K new] m]')
t('df.self',('K',['self {method s {} {return s}}',M]),'puts [K s]')
t('df.selfword',('K',['self method s {} {return s}','self export s','self variable q','self forward l list 1']),'puts [K s][K l]')
t('df.selfmixin',('X',['method s {} {return s}']),('K',['self mixin X']),'puts [K s]')
t('df.selffilter',('K',['self method f args {next {*}$args}','self filter f',M]),'puts [[K new] m]')
t('df.selfself',('K',[M]),'oo::define K {puts [self]}')
t('df.dellater',('K',[M,'method z {} {}']),'oo::define K deletemethod z\nputs [[K new] m]')
t('df.delagain',('K',[M,'method z {} {}','deletemethod z','method z {} {return z}']),'puts [[K new] z]')
t('df.delcond',('K',[M]),'if {"m" in [info class methods K]} {oo::define K deletemethod m}\nputs [info class methods K]')
t('df.delproc',('K',[M]),'proc add {c n} {oo::define $c method $n {} {}}\nadd K z\noo::define K deletemethod z\nputs ok')
t('df.dellooped',('K',[M]),'foreach n {p q} {oo::define K method $n {} {}}\noo::define K deletemethod p q\nputs [info class methods K]')
t('df.delobj',('K',[M]),'K create o\noo::objdefine o method z {} {}\noo::objdefine o deletemethod z\nputs [o m]')
t('df.renlater',('K',[M]),'oo::define K renamemethod m k\nputs [[K new] k]')
t('df.renobj',('K',[M]),'K create o\noo::objdefine o {\n    method z {} {return z}\n    renamemethod z y\n}\nputs [o y]')
t('df.exportmissing',('K',[M,'export nothere','unexport other']),'puts [[K new] m]')
t('df.objwords',('X',['method s {} {return s}']),('K',[M]),'K create o\noo::objdefine o {\n    mixin X\n    forward l list 1\n    export l\n    variable v\n    method q {} {return q}\n    unexport q\n    filter\n}\nputs [o s][o l]')
t('df.objclass',('A',[M]),('K',['method z {} {}']),'K create o\noo::objdefine o class A\nputs [o m]')
t('df.ownword',('K',[M]),'proc ::oo::define::prop {n} {uplevel 1 [list variable $n]}\noo::define K prop a\noo::class create L {prop b; method m {} {return l}}\nputs [[L new] m]')
t('df.ownwordfirst','proc ::oo::define::prop {n} {uplevel 1 [list variable $n]}\n',('K',['prop b',M]),'puts [[K new] m]')
t('df.ownwordns','namespace eval ::oo::define {proc prop {n} {uplevel 1 [list variable $n]}}\n',('K',['prop b',M]),'puts [[K new] m]')
t('df.ownwordalias','interp alias {} ::oo::define::ivar {} ::oo::define::variable\n',('K',['ivar b',M]),'puts [[K new] m]')
t('df.ownwordrename','rename ::oo::define::variable ::oo::define::ivar\nproc ::oo::define::variable args {uplevel 1 [list ivar {*}$args]}\n',('K',['variable b','ivar c',M]),'puts [[K new] m]')
t('df.ownwordobj','proc ::oo::objdefine::note args {}\n',('K',[M]),'K create o\noo::objdefine o note hi\nputs [o m]')
t('df.ownwordloop','foreach w {pub priv} {proc ::oo::define::$w {n a b} {uplevel 1 [list method $n $a $b]}}\n',('K',['pub m {} {return m}']),'puts [[K new] m]')
t('df.ownwordstr','set p ::oo::define::prop\nproc $p n {}\n',('K',['prop b',M]),'puts [[K new] m]')
t('df.anycommand',('K',['puts inbody',M,'set ::g 1']),'puts [[K new] m]$g')
t('df.globalproc','proc helper {} {puts h}\n',('K',['helper',M]),'puts [[K new] m]')
t('df.loopbody','oo::class create K {foreach n {a b} {method $n {} [list return $n]}}\nputs [[K new] a][[K new] b]')
t('df.ifbody','oo::class create K {if {1} {method m {} {return m}} else {method m {} {return n}}}\nputs [[K new] m]')
t('df.slotops',('X',['method s {} {return s}']),('K',['variable -set a b','variable -append c','mixin -set X','filter -clear','variable -clear',M]),'puts [[K new] s]')
t('df.slotops9',('X',['method s {} {return s}']),('K',['mixin -append X','mixin -remove X','mixin -prepend X','variable -appendifnew a','variable a',M]),'puts [[K new] s]',min=9)
t('df.new9',('K',['private {variable p; method q {} {return q}}','initialise {variable z 1}','initialize {}','classmethod c {} {return c}','method h -export {} {return h}','method i -unexport {} {}','method j -private {} {}']),'puts [K c][[K new] h]',min=9)
t('df.definitionns','namespace eval ::mydef {namespace path ::oo::define; proc field n {uplevel 1 [list variable $n]}}\n',('Me',['superclass oo::class','definitionnamespace ::mydef']),('K',['field a',M],'Me'),'puts [[K new] m]',min=9)
t('df.definitionnsself','namespace eval ::mydef {namespace path ::oo::define; proc field n {uplevel 1 [list variable $n]}}\noo::class create Me {superclass oo::class; self method x {} {}}\noo::define Me definitionnamespace -class ::mydef\nMe create K {field a; method m {} {return m}}\nputs [[K new] m]',min=9)
t('df.superself',('A',[M]),('K',['superclass A']),'oo::define K superclass\nputs [info class superclasses K]')
t('df.mixinclear',('X',[M]),('K',['mixin X']),'oo::define K mixin\nputs [info class mixins K]')
t('df.redefctor',('K',['constructor {a} {puts $a}','constructor {} {puts none}']),'K new')
t('df.oodefineproc',('K',[M]),'proc def {c args} {uplevel 1 [list oo::define $c {*}$args]}\ndef K method z {} {return z}\nputs [[K new] z]')
t('df.tricky',('K',['method "a b" {} {return ab}','method {} {} {return e}','export {}','method -x {} {return dx}','export -x']),'puts [[K new] "a b"][[K new] {}][[K new] -x]')
t('df.variablecolon',('K',['variable a','variable a b','variable']),'puts [info class variables K]')
# W127
C='oo::configurable'
t('pr.simple',('K',['property a b'],C),'set o [K new]\n$o configure -a 1 -b 2\nputs [$o configure -a]',min=9)
t('pr.newword',('K',['property a'],C),'puts [[K new] configure -a 1]',min=9)
t('pr.inherit',('A',['property a'],C),('K',['superclass A','property b'],C),'set o [K new]\n$o configure -a 1 -b 2\nputs [$o configure]',min=9)
t('pr.inheritplain',('A',['property a'],C),('K',['superclass A']),'set o [K new]\n$o configure -a 1\nputs [$o configure -a]',min=9)
t('pr.late',('K',['property a'],C),'oo::define K property b\nset o [K new]\n$o configure -b 1\nputs [$o configure -b]',min=9)
t('pr.lateproc',('K',['property a'],C),'proc addp {c n} {oo::define $c property $n}\naddp K b\nset o [K new]\n$o configure -b 1\nputs [$o configure -b]',min=9)
t('pr.lateloop',('K',['property a'],C),'foreach n {b c} {oo::define K property $n}\nset o [K new]\n$o configure -b 1 -c 2\nputs [$o configure -c]',min=9)
t('pr.objprop',('K',['property a'],C),'set o [K new]\noo::objdefine $o property z\n$o configure -z 1\nputs [$o configure -z]',min=9)
t('pr.mixin',('X',['property x'],C),('K',['property a','mixin X'],C),'set o [K new]\n$o configure -x 1\nputs [$o configure -x]',min=9)
t('pr.mixinobj',('X',['property x'],C),('K',['property a'],C),'set o [K new]\noo::objdefine $o mixin X\n$o configure -x 1\nputs [$o configure -x]',min=9)
t('pr.abbrev',('K',['property colour'],C),'set o [K new]\n$o configure -col 1\nputs [$o configure -colo]',min=9)
t('pr.getset',('K',['property a -get {return g} -set {puts $value}','property ro -kind readable -get {return r}','property wo -kind writable -set {puts w}'],C),'set o [K new]\n$o configure -a 1 -wo 2\nputs [$o configure -ro]',min=9)
t('pr.dash',('K',['property -a'],C),'set o [K new]\nputs [$o configure]',min=9)
t('pr.support',('K',['property a','method _g {} {return s}'],C),'oo::configuresupport::readableproperties\nputs ok',min=9)
t('pr.supportslot',('K',['property a','method <ReadProp-s> {} {return s}','::oo::configuresupport::readableproperties -append -s'],C),'puts [[K new] configure -s]',min=9)
t('pr.supportslotlate',('K',['property a','method <ReadProp-s> {} {return s}'],C),'oo::define K ::oo::configuresupport::readableproperties -append -s\nputs [[K new] configure -s]',min=9)
t('pr.own',('K',['property a','method configure args {return own}'],C),'puts [[K new] configure -zz 1]',min=9)
t('pr.ownsub',('A',['property a'],C),('K',['superclass A','method configure args {return own}']),'puts [[K new] configure -zz 1]',min=9)
t('pr.ownobj',('K',['property a'],C),'set o [K new]\noo::objdefine $o method configure args {return own}\nputs [$o configure -zz 1]',min=9)
t('pr.ownmixin',('X',['method configure args {return own}']),('K',['property a','mixin X'],C),'puts [[K new] configure -zz 1]',min=9)
t('pr.filter',('K',['property a','method f args {return f}','filter f'],C),'puts [[K new] configure -zz 1]',min=9)
t('pr.redefinedvar',('K',['property a'],C),('L',['property l'],C),'set o [K new]\nset o [L new]\n$o configure -l 1\nputs [$o configure -l]',min=9)
t('pr.branchvar',('K',['property a'],C),('L',['property l'],C),'if {[clock seconds] < 5} {set o [K new]} else {set o [L new]}\n$o configure -l 1\nputs [$o configure -l]',min=9)
t('pr.loopvar',('K',['property a'],C),('L',['property l'],C),'foreach {c p} {K a L l} {set o [$c new]; $o configure -$p 1; puts [$o configure -$p]}',min=9)
t('pr.classchange',('K',['property a'],C),('L',['property l'],C),'set o [K new]\noo::objdefine $o class L\n$o configure -l 1\nputs [$o configure -l]',min=9)
t('pr.redefclass',('K',['property a'],C),'K destroy\noo::configurable create K {property z}\nset o [K new]\n$o configure -z 1\nputs [$o configure -z]',min=9)
t('pr.catch',('K',['property a'],C),'puts [catch {[K new] configure -zz 1}]',min=9)
t('pr.inmethod',('K',['property a','constructor args {my configure -a 0 {*}$args}','method g {} {my configure -a}'],C),'puts [[K new -a 4] g]',min=9)
t('pr.inmethodsub',('A',['property a','method g {} {my configure -b}'],C),('K',['superclass A','property b','constructor {} {my configure -b 5}'],C),'puts [[K new] g]',min=9)
t('pr.dynname',('K',['property a'],C),'set n colour\noo::define K property $n\nset o [K new]\n$o configure -colour 1\nputs [$o configure -colour]',min=9)
t('pr.user86',('K',['method configure args {return [llength $args]}','method cget o {return $o}']),'set o [K new]\nputs [$o configure -x 1][$o cget -x]')
t('pr.user86ctor',('K',['constructor args {array set ::q $args}','method configure args {array set ::q $args}']),'set o [K new -a 1]\n$o configure -b 2\nputs [lsort [array names q]]')
def build(k,f):
    s='';inc=[];n=0
    for p in T[k]:
        if isinstance(p,str):s+=p if p.endswith('\n') else p+'\n';continue
        a,b,*m=p;m=m[0] if m else O;x=FORMS[f](a,b,m)
        if '@INC@' in x:
            n+=1;i=f'{V}.{k}.{f}.inc{n}.txt.tcl';inc.append((i,INC[f](a,b,m)));x=x.replace('@INC@',i)
        s+=x
    return ('package require TclOO\n' if v<9 else '')+s,inc
P={}
for k in T:
    if re.search(os.environ.get('ONLY','.'),k):
        for f in (FORMS if any(not isinstance(p,str) for p in T[k]) else ['create']):P[f'{k}.{f}']=build(k,f)
i,n=map(int,os.environ.get('SHARE','1/1').split('/'));K=sorted(P)[i-1::n]
for k in K:
    open(f't/{V}.{k}.tcl','w').write(P[k][0])
    for a,b in P[k][1]:open('t/'+a,'w').write(b)
def tc(k):
    try:r=subprocess.run(['tclsh'+V,f't/{V}.{k}.tcl'],capture_output=True,text=True,timeout=20,stdin=subprocess.DEVNULL)
    except subprocess.TimeoutExpired:return k,'timeout'
    return k,'' if r.returncode==0 else (r.stderr.split('\n')[0] or '?')
def dg(a):
    b,k=a;F=[f't/{V}.{k}.tcl']+['t/'+x for x,_ in P[k][1]]
    r=subprocess.run(['../../bin/tcl-'+b,'diag','--dialect','tcl'+V]+F,capture_output=True,text=True);assert 'diagnostics=' in r.stderr,(k,r.stderr[:200])
    return b,k,re.findall(r':(\d+):\d+: \w+ +(W127|W159|W160|W315) +(.*)',r.stdout)
with ThreadPoolExecutor(5) as e:
    E=dict(e.map(tc,K));X={(b,k):w for b,k,w in e.map(dg,[(b,k) for b in B for k in K])}
ok=[k for k in K if not E[k]];print(V,len(T),'templates',len(K),'programs run',len(ok),'raise',len(K)-len(ok))
dead=sorted({k.rsplit('.',1)[0] for k in K}-{k.rsplit('.',1)[0] for k in ok})
for d in dead:print('  never runs:',d,next(E[k] for k in K if k.rsplit('.',1)[0]==d))
for b in B:
    f=[(k,w) for k in ok for w in [X[b,k]] if w]
    print(b,'FALSE',len(f),dict(collections.Counter(c[1] for k,w in f for c in w)),'| programs that raise and get one of the four',sum(bool(X[b,k]) for k in K if E[k]))
    g=collections.defaultdict(list)
    for k,w in f:g[k.rsplit('.',1)[0],w[0][1]].append(k.rsplit('.',1)[1])
    for (k,c),l in sorted(g.items()):print('  ',c,k,' '.join(l),'|',next(w[0][2] for q,w in f if q.startswith(k+'.'))[:110])
