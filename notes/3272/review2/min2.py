from b import *
P=[]
for w in ['[expr {[string length "[string length $v]"]}]','[expr {[string length "$v"]}]','[expr {[string length "a[string length $v]"] + 0}]','[expr {[string length [string length $v]]}]','[string length "[string length $v]"]','[expr {"[string length $v]" + 1}]','[expr {[string length "[set $v 3]"]}]']:
    for s in ['incr t %s','set t %s','switch %s {1 {puts one}}','lappend t %s','foreach q %s {}','foreach [list q %s] 1 {}','return %s','if {%s} {puts y}'.replace('%s','[string length %s]')]:
        for m in ['set v n\nset t 0\n'+s%w+'\nset v 5\nputs $v$t\n','proc p {} {\nset v n\nset t 0\n'+s%w+'\nset v 5\nputs $v$t\n}\nputs [p]\n']: P.append((m,'8.6'))
P+=[(s,'8.6') for s in ['proc p {i} {\nupvar 0 a($i) m\nset m 5\nputs $a(x)\n}\np x\n','proc p {i} {\nupvar 0 a($i) m\nincr m\nif {[info exists a(x)]} {puts $a(x)}\n}\np x\n','proc p {i} {\nupvar 0 a($i) m\nset m 5\nputs [array get a]\n}\np x\n','proc p {i} {\nupvar 0 ::ns::$i m\nset m 5\nputs $::ns::x\n}\nnamespace eval ns {}\np x\n',
'proc p {i} {\nset a(x) 1\nputs [upvar 0 a($i) m]\nif {[info exists m]} {puts yes} else {puts no}\nputs $m\n}\np x\n','proc p {i} {\nset a(x) 1\nputs [upvar 0 $i m]\nputs $m\n}\np a(x)\n',
'proc p {i} {\nset a(x) 1\ncatch {upvar 0 a($i) m} r\nputs $m\n}\np x\n',
"proc p {v} {\nset o 5\ntry {error x} on error \"$v o\" {puts $o}\n}\np {e z}\n","proc p {v} {\ntry {error x} on error \"$v o\" {puts $o}\n}\np {e z}\n"]]
r=campaign(P); print(summary(r))
for x in r:
    k=''.join('.' if ok(x,b) else 'X' for b in x['res'])
    if k[0]=='X' or 'upvar' in x['src'] or 'v o' in x['src']: print('#',k,x['src'].replace('\n','; '),x['o'][:2],x['res']['k9'][1][:2],x['dg'])
