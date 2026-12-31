# method `go` is renamed to `run` at |; objects made again, empty results, handlers, classes of one last name in two namespaces
A='oo::class create A {method |go {} {puts a}}\n';B='oo::class create B {method go {} {puts b}}\n';Bn='oo::class create B {method no {} {puts b}}\n'
M={ # how the object changes; $o holds an A before
'cr':'$o destroy\nB create $o\n','crq':'$o destroy\nset o [B create $o]\n','ren':'rename $o {}\nB create $o\n','crn':'$o destroy\nset n $o\nB create $n\n','crc':'$o destroy\nset c B\n$c create $o\n','crp':'proc mk {c n} {$c create $n}\n$o destroy\nmk B $o\n','crf':'proc re {n} {$n destroy; B create $n}\nre $o\n','cls':'oo::objdefine $o class B\n','clsf':'proc sw {x} {oo::objdefine $x class B}\nsw $o\n','clsc':'set c B\noo::objdefine $o class $c\n','mv':'$o destroy\nset t [B new]\nrename $t $o\n','proc':'$o destroy\nproc $o {m} {puts p$m}\n','ali':'$o destroy\ninterp alias {} $o {} puts\n','same':'$o destroy\nA create $o\n','none':'','cre':'$o destroy\neval [list B create $o]\n','lit':'x destroy\nB create x\n','loop':'foreach c {B} {$o destroy; $c create $o}\n'}
P={}
for k,m in M.items():
    for nb,b in (('B',B),('N',Bn)):
        for u,c in (('d','catch {$o go} r\nputs $r\n'),('p','proc use {x} {$x go}\ncatch {use $o} r\nputs $r\n'),('b','$o go\n@catch {$o go} r\nputs $r\n')):
            t=A+b+'set o [A create x]\n';P[f'again.{k}.{nb}.{u}']=t+(c.replace('@',m) if '@' in c else m+c)
E={ # an empty result
'if':'method make f {if {$f} {return [A new]}}','ret':'method make f {if {!$f} {return}; return [A new]}','else':'method make f {if {$f} {return [A new]} else {return {}}}','sw':'method make f {switch $f 1 {return [A new]}}','wh':'method make f {while {$f} {return [A new]}}','fe':'method make f {foreach i $f {if {$i} {return [A new]}}}','all':'method make f {return [A new]}'}
H={'no':'','unk':'proc unknown {args} {puts u$args}\n','nsu':'proc hh {args} {puts h$args; return}\nnamespace unknown hh\n','nsl':'namespace unknown {puts}\n','emp':'proc {} {args} {puts e$args}\n','go':'proc go {} {puts g}\n','emren':'proc zz {args} {puts z$args}\nrename zz {}\n','alia':'interp alias {} unknown {} puts U\n','emob':'oo::class create Z {method go {} {puts z}}\nZ create {}\n' }
U={'v':'set o [[C new] make $f]\ncatch {$o go} r\nputs $r\n','vx':'set o [[C new] make $f]\ncatch {{*}$o go} r\nputs $r\n','cx':'set c [C new]\ncatch {{*}[$c make $f] go} r\nputs $r\n','c':'set c [C new]\ncatch {[$c make $f] go} r\nputs $r\n','par':'proc use {o} {$o go}\ncatch {use [[C new] make $f]} r\nputs $r\n','ns':'namespace eval q {proc w {o} {$o go}}\ncatch {q::w [[C new] make $f]} r\nputs $r\n'}
for e,m in E.items():
    for h,x in H.items():
        for u,c in U.items():
            for f in '01':P[f'empty.{e}.{h}.{u}.{f}']=A+f'oo::class create C {{{m}}}\n'+x+f'set f {f}\n'+c
# classes of one last name: rename moves ::p::K (or ::K)
K='namespace eval p {oo::class create K {method |go {} {puts pk}}}\noo::class create K {method go {} {puts gk}}\n';K2=K.replace('|','').replace('puts gk','puts gk',1);K2='namespace eval p {oo::class create K {method go {} {puts pk}}}\noo::class create K {method |go {} {puts gk}}\n'
V={'none':'','away':'rename ::p::K ::p::S\n','glob':'rename ::K ::S\n','rel':'namespace eval p {rename K S}\n','in':'proc p::mv {} {rename K S}\np::mv\n','swap':'rename ::p::K ::p::T\nrename ::K ::p::K\n','comp':'set n S\nrename ::p::K ::p::$n\n','del':'rename ::p::K {}\n','late':'proc mv {} {rename ::p::K ::p::S}\nmv\n','imp':'rename ::K ::L\nnamespace eval p {namespace export K}\nnamespace import p::K\n'}
W={'p':'namespace eval p {catch {[K new] go} r; puts $r}\n','g':'catch {[K new] go} r\nputs $r\n','f':'catch {[::p::K new] go} r\nputs $r\n','pp':'proc p::u {} {[K new] go}\ncatch p::u r\nputs $r\n','s':'catch {[::p::S new] go} r\nputs $r\n','v':'set o [p::K new]\n@$o go\ncatch {[p::K new] go} r\nputs $r\n','two':'proc p::u {} {catch {[K new] go} r; puts $r}\np::u\n@p::u\n'}
for g,k in (('P',K),('G',K2)):
    for v,m in V.items():
        for w,c in W.items():P[f'ns.{g}.{v}.{w}']=k+(c.replace('@',m) if '@' in c else m+c)
