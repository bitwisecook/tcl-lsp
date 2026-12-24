import sys,re,os,itertools;sys.path.insert(0,'../w299');import val
P={}
for i in '3305 3311 3314 3335 3349 3389'.split():
    for n,m in enumerate(re.findall(r'```tcl\n(.*?)\n```',open(f'iss/{i}.md').read(),re.S),1):P[f'{i}.{n}']=m
ex={'break':'break','ret':'return R','err':'error E','putsb':'puts x; break','cond':'if {$t ne "q"} {break} else {return Z}','fall':'puts x','cont':'puts c; continue','sw':'switch a {a {break} default {return D}}'}
hd={'each':('foreach t $a','{} {1} {1 2}'),'each2':('foreach {t u} $a','{} {1 2}'),'eachp':('foreach t $a w {}','{} {1}'),'dictf':('dict for {t w} $a','{} {k v}'),'lit':('foreach t {}','{}'),'lit1':('foreach t {7}','{}'),'lista':('foreach t [lrange $a 1 end]','{1} {1 2}'),
 'for':('for {set t 0} {$t < [llength $a]} {incr t}','{} {1 2}'),'while':('while {$t < [llength $a]}','{} {1 2}'),'one':('set c 10; foreach t $c','{}'),'sp':('set c {a b}; foreach t $c','{}'),'lb':('set c {{a b}}; foreach t $c','{}')}
for (h,(H,A)),(e,B) in itertools.product(hd.items(),ex.items()):
    if h=='while' and e in('fall','cont'):B='incr t; '+B
    P[f'{h}.{e}']='proc d {a} {\n set t 0\n set u 5\n '+H+' {'+B+'}\n puts "$t $u"\n return end\n}\nforeach q {'+A+'} {puts [catch {d $q} m]:$m}'
    if not(h in('each','each2','eachp','dictf','lista','for','while')):
        P[f'top.{h}.{e}']='set a {1 2}\nset t 0\n'+H+' {'+B.replace('return R','break')+'}\nputs $t'
ns={'plain':'puts $::g','file':'variable dir [file join $::g x]','var':'variable v $::g; puts $v','list':'set r [list $::g]; puts $r','proc':'proc q {} {puts $::g}; q','fall':'puts $g','glob':'puts [set ::g]','info':'puts [info exists ::g]','incr':'incr ::g','nest':'namespace eval m {puts $::g}','if':'if {$::g > 2} {puts y}','up':'upvar #0 g z; puts $z','cmd':'puts [expr {$::g+1}]','wr':'set ::g 9','none':'puts hi'}
for k,b in ns.items():
    for w,(l,r) in {'b':('{','}'),'c':(':: {','}')}.items():
        N='n ' if w=='b' else ''
        P[f'ns.{k}.{w}']=f'set g 3\nnamespace eval {N}{l}{b}{r}\nset g 4\nputs $g'
        P[f'nsr.{k}.{w}']=f'set g 3\nnamespace eval {N}{l}{b}{r}\nputs $g'
lk={'up0':'upvar #0 g z','up00':'upvar 0 ::g z','nsup':'namespace upvar :: g z','up':'upvar 0 g z'}
us={'w':'set z 5','i':'incr z','r':'puts $z','a':'append z 1','u':'unset z','rw':'puts $z; set z 6','c':'puts [catch {incr z} m]$m','ex':'puts [info exists z]'}
for (a,L),(b,U) in itertools.product(lk.items(),us.items()):
    P[f'lk.{a}.{b}.1']=f'set g 3\n{L}\n{U}\nputs [info exists g]\nif {{[info exists g]}} {{puts $g}}'
    P[f'lk.{a}.{b}.2']=f'set g 3\n{L}\n{U}\nset g 4\nputs $g'
    P[f'lk.{a}.{b}.3']=f'{L}\nset g 3\n{U}\nset g 4\nputs $g$z'
    P[f'lk.{a}.{b}.4']=f'proc f {{}} {{global g; puts $g}}\nset g 3\n{L}\n{U}\ncatch f\nset ::g 8\nputs $z'
vs=os.environ['V'].split()
val.go(P,sys.argv[1:],vs)
