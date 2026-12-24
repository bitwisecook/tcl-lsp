from b import *
P=[
'set v n\nset t 0\nincr t [expr {[string length "[regexp b abc $v]"]}]\nset v 5\nputs $v$t\n',
'set v n\nputs [expr {[string length "[regexp b abc $v]"]}]\nset v 5\nputs $v\n',
'set v n\nputs [expr {[string length "[set $v 3]"]}]\nset v 5\nputs $v\n',
'set v n\nputs [expr {[string length "a$v"]}]\nset v 5\nputs $v\n',
'set v n\nputs [expr {[string length "[string length $v]"]}]\nset v 5\nputs $v\n',
'set v n\nif {[string length "[regexp b abc $v]"]} {puts y}\nset v 5\nputs $v\n',
'proc p {} {\nset v n\nputs [expr {[string length "[regexp b abc $v]"]}]\nset v 5\nputs $v\n}\np\n',
'proc p {} {\nset v n\nputs [expr {[string length "[string length $v]"]}]\nset v 5\nputs $v\n}\np\n',
'proc p {} {\nset v n\nputs [expr {[llength [regexp b abc $v]]}]\nset v 5\nputs $v\n}\np\n',
'proc p {} {\nset v n\nputs [expr {[catch {regexp b abc $v}]}]\nset v 5\nputs $v\n}\np\n',
'proc p {} {\nset v 1\nputs a\nunset v\n}\np\n',
'proc p {} {\nset n 4\nset v n\ncatch {set n} r; puts $r\nunset v\n}\np\n',
'set n 41\ntry {puts a} on error n {}\nunset n\nputs end\n',
'set n 41\ntry {puts a} on error n - on ok {} {}\nunset n\nputs end\n',
'set n 41\ncatch {puts a; puts b} n\nunset n\nputs end\n',
'proc p {} {\nset c n\nset r [catch {list}]; puts $c\nset n 1;unset -nocomplain n; set n 2; puts $n\nputs $c\n}\np\n',
'proc p {} {\nset c n\nset k x\ncatch {if {"x[foreach q {} {}]" eq "x"} {}} r; puts $r\nputs $k\nputs $c\n}\np\n',
'proc p {} {\nset c n\nset k x\ncatch {if {"x[foreach {$v} {} {}]" eq "x"} {}} r\nputs $c$k\n}\np\n',
'proc p {} {\nset c n\nset d m\ncatch {if {[llength {}]} {}} r\nputs $c$d\n}\np\n',
'proc p {} {\nset n 41\nset v q\ncatch {try {error a} on error n {}} r\nputs $v$n\n}\np\n',
'proc p {} {\nset n 41\nputs [try {error a} on error n {list 3}]\nputs $n\n}\np\n',
'proc p {} {\nset n 41\nif 1 "set n 3"\nputs $n\n}\np\n',
'proc p {i} {\nset a(x) 1\nset r [catch {upvar 0 a($i) m}]\nset m 5\nputs $a(x)\n}\np x\n',
'proc p {i} {\nset a(x) 1\nif {[catch {upvar 0 a($i) m}]} return\nset m 5\nset a(x) 7\nputs $m\n}\np x\n',
'proc p {i} {\nset ::ns::x 1\nif {[catch {upvar 0 ::ns::$i m}]} return\nif {[info exists m]} {puts yes} else {puts no}\n}\nnamespace eval ns {}\np x\n',
'proc p {v} {\nset n 0\ntime {upvar 0 a($v) m}\nset a(x) 1\nset m 5\nputs $a(x)\n}\np x\n',
'proc p {v} {\nupvar 0 a($v) m\nset m 5\nputs $a(x)\n}\np x\n',
"proc p {} {\nset o 5\nset v {e z}\ntry {error x} on error \"$v o\" {}\nputs $o\n}\np\n",
'proc h {v} {set $v 5}\nset n 1\nh ::n\nputs $n\n',
'proc h {v} {foreach $v 5 {}}\nset n 1\nh ::n\nputs $n\n',
'proc h {v} {set ::$v 5}\nset n 1\nh n\nputs $n\n',
]
r=campaign([(s,'8.6') for s in P]); print(summary(r))
for x in r: print('#',''.join('.' if ok(x,b) else 'X' for b in x['res']),x['src'].replace('\n','; ')); 
for x in r:
    if not ok(x,'k9'): sh(x)
