# key -> list of (kind, source). kinds: opt min minc mina vm rt
C={}
def c(k,*a): C.setdefault(k,[]).extend(a)
c('paren',('opt','proc p {x} {return [expr {(1 ? $x : 1) ? 5 : 6}]}\nputs [p 3]'),('opt','proc p {x} {if {($x ? 0 : 1) ? 0 : 1} {puts yes} else {puts no}}\np 1'),
 ('min','proc p {a b} {if {(5 ? 1 : 1) ? !($a && $b) : 1} {return bad}; return ok}\nputs [p 1 1]'),('min','puts [expr {(1 ? 1 : 1) ? !(1 && 1) : 1}]'),
 ('opt','proc p2 {x2} {\n set a2 -1\n if {(($x2 ? $a2 : 5) ? 1 : 1) + 1} {puts 1}\n}\np2 1'))
c('o122',('opt','proc f {n} {\n    lappend acc $n\n    if {$n == 0} {return $acc}\n    return [f [expr {$n-1}]]\n}\nputs [f 3]'),
 ('opt','proc f {n} {\n    if {$n == 0} {return [info exists seen]}\n    set seen 1\n    return [f [expr {$n-1}]]\n}\nputs [f 2]'),
 ('opt','proc f {n} {\n    if {$n == 0} {return [info level]}\n    return [f [expr {$n-1}]]\n}\nputs [f 3]'),
 ('opt','proc f {n} {\n    append s $n\n    if {$n == 0} {return $s}\n    return [f [expr {$n-1}]]\n}\nputs [f 3]'))
c('o115',('opt','set x 5\nputs [expr {[expr {$x - 2}] - [expr {$x - 4}]}]'),('opt','proc p {x} {return [expr {[expr {$x - 2}] - [expr {$x - 4}]}]}\nputs [p 5]'),
 ('opt','proc p {x y} {if {[expr {$x > 1}] && [expr {$y > 1}]} {puts yes} else {puts no}}\np 2 2'),
 ('mina','proc p {x y} {if {[expr {$x > 1}] && [expr {$y > 1}]} {puts yes} else {puts no}}\np 2 2'))
c('strexpr',('opt','puts [expr {"b c"}]'),('opt','proc p {} {set a 3; puts [expr {";$a"}]}\np'),('opt','puts [expr {""}]'),('opt','puts [expr {1 ? "a b" : "c"}]'))
c('foreach1',('opt','proc p {} {\n    set c 10\n    foreach l $c {puts "l=$l"}\n    puts ok\n}\np'),('opt','set c abc\nforeach l $c {}\nputs ok'),('opt','proc p {} {set c 10; foreach {i x} $c {puts $i}; puts ok}\np'))
c('foreachq',('opt','proc c {} {puts RAN; return z}\nproc p {b} {\n    set l {a $b [c]}\n    foreach y $l {puts $y}\n}\np 1'),('opt','proc p {} {\n    set l "a \\\\\\{b"\n    foreach y $l {puts $y}\n}\np'))
c('brace',('opt','proc p {} {\n    set l "\\{"\n    puts "x$l"\n}\np'),('opt','proc p {} {\n    set l "\\}"\n    if {$l eq "a"} {puts a} else {puts "x$l"}\n}\np'))
c('result',('opt','proc p {} {\n    set n 2\n    if {$n > 5} {puts x}\n}\nputs <[p]>'),('opt','proc p {} {\n    set n 2\n    switch $n {5 {puts x}}\n}\nputs <[p]>'),('opt','proc p {x} {\n    set n [expr {abs($x) | 16}]\n}\nputs <[p 100]>'),('opt','proc p {a} {\n    set x 2147483647\n    set n [expr {abs($x ? 100 : $a) | 16}]\n}\nputs <[p 3]>'))
c('o104',('opt','proc p {} {\n    set x 0\n    set l h\n    append l "$x "\n    puts <$l>\n}\np'),('opt','set x 0\nset l h\nappend l "$x "\nputs [list 1 $l]'),('opt','proc p {} {\n    set l h\n    append l "a\\n"\n    append l "b\\n"\n    return $l\n}\nputs <[p]>'))
c('chain',('opt','proc a {} {if {1} {puts $i}}\nproc p {} {\n    set c 16\n    set i [string length $c]\n    return 1\n}\nputs [p]'),('opt','proc p1 {a1} {\n    if {1 ^ $a1} {}\n    set z1 1; set x1 1; set a1 $z1\n    return 1\n}\nputs [p1 1]'))
c('for',('opt','for {set i 0} {$i < 4} {incr i} {break}\nputs done'),('opt','proc p {} {\n    for {set i 0} {$i < 4} {incr i} {return found}\n}\nputs [p]'))
c('o107',('opt','proc p {a} {\n    set b 5\n    foreach x {1 2} {if {$b > 9} break; puts $x}\n}\np 1'),('opt','proc p {} {\n    set b 5\n    if {$b > 9} return\n    puts ok\n}\np'))
c('catch',('opt','proc p {} {\n    set b 10\n    if {[catch {puts $b[string length abc]} e]} {puts E:$e}\n    set b 1\n    return $b\n}\nputs [p]'),
 ('opt','proc p {} {\n    set b 10\n    if {[catch {puts [expr {$b}]} e]} {puts E:$e}\n    set b 1\n    return $b\n}\nputs [p]'),
 ('opt','proc p {f} {\n    set b 10\n    if {[catch {if {$f} {set b 1}} e]} {puts E:$e}\n    puts $b\n}\np 0'),
 ('opt','proc p {} {\n    set n 7\n    if {[catch {error x; set n 1} e]} {puts E:$e}\n    puts $n\n}\np'),
 ('opt','proc p {} {\n    set c 3\n    if {[catch {return [incr c]} e]} {puts E:$e}\n    set d [list k $c]\n    puts $d\n}\np'),
 ('opt','proc g {a b} {puts $b; return $b}\nset l 1\nincr l 2\nputs [catch {g 4 <$l} m]'))
c('foreache',('opt','proc p {} {\n    set l 08\n    foreach l {} {return 1}\n    puts $l\n}\np'),('opt','proc p {x} {\n    set l 08\n    foreach l $x {puts in}\n    puts $l\n}\np {}'))
c('incr84',('opt','proc p {} {\n    set a 3\n    if {2} {\n        incr a\n    }\n    return ok\n}\nputs [p]'))
c('evalhdr',('opt','proc p {} {set v 1; uplevel 0 {incr v}; puts $v; eval {set v 7}; puts $v; eval set v 8; puts $v; eval [list set v 9]; puts $v}\np'))
c('foreach3281',('opt','proc p {} {\n    set a 1\n    foreach {a b} [list 5 $a] break\n    puts $a,$b\n}\np'))
c('subst',('opt','proc p {} {set x 5; puts $x; set x 6; puts [subst {$x}]}\np'))
c('vappend',('vm','proc x {} {return RAN}\nproc p {} {append s {[x]}; puts $s}\np'),('vm','proc p {} {append s "\\n"; puts [string length $s]}\np'),('vm','proc p {} {append s "\\x41"; puts $s}\np'),('vm','proc p {} {lappend s {[x]} a\\ b; puts $s}\nproc x {} {return RAN}\np'),('vm','proc p {} {set s {1 2}; lset s 0 {[x]}; puts $s}\nproc x {} {return RAN}\np'),('vm','proc p {} {set d {}; dict set d k {[x]}; puts $d}\nproc x {} {return RAN}\np'),('vm','proc p {} {set d {}; dict append d k "\\n"; puts [string length $d]}\np'))
c('vcatch',('vm','proc p {} {\n    foreach i {1 2 3} {\n        catch {break}\n        puts $i\n    }\n    puts done\n}\np'),('vm','proc p {} {\n    foreach i {1 2} {\n        catch {continue}\n        puts $i\n    }\n    puts done\n}\np'))
c('vcatchret',('vm','proc p {x} {\n    set r [catch {return $x} e]\n    puts "$r $e"\n}\np 5'),('vm','proc p {x} {\n    if {[catch {return -code error $x} e]} {puts E:$e}\n}\np boom'))
c('v84int',('vm','proc q {} {puts called; return 1}\nproc p {x} {puts [expr {int($x || [q])}]}\np 1'),('vm','proc q {} {puts called; return 1}\nproc p {x} {puts [expr {int($x ? 5 : [q])}]}\np 1'))
c('verrinfo',('vm','proc p {} {\n    foreach n 7 {switch -- $q {a {puts a} default {puts b}}}\n}\ncatch p\nputs $::errorInfo'))
c('vquote',('vm','lappend l #a\nputs $l'),('rt','lappend l #a\nputs $l'))
c('rtail',('rt','proc p {} {puts [catch {tailcall set y 3} e]; return end}\nputs <[p]>'),('vm','proc p {} {puts [catch {tailcall set y 3} e]; return end}\nputs <[p]>'))
c('rexpr',('rt','set x 0x10\nputs [expr {$x}]'),('rt','puts [expr {"0x10"}]'),('vm','set x 0x10\nputs [expr {$x}]'),('rt','puts [expr {1e3}]'),('rt','set x 1e3; puts [expr {$x}]'))
c('rpow',('rt','puts [expr {010 ** 1}]'),('vm','puts [expr {010 ** 1}]'))
c('mabbr',('mina','proc p {} {return -code error oops}\nputs [catch p m]:$m'),('mina','proc p {} {return -code error -errorcode {A B} oops}\nputs [catch p m]:$m:$::errorCode'),('mina','unset -nocomplain x\nputs ok'),('mina','puts -nonewline a\nputs b'),('mina','set f [open /dev/null]\nputs <[read -nonewline $f]>'),('mina','puts [exec -keepnewline echo hi]'),
 ('mina','oo::class create C {method m {} {my variable n; set n 1}}\nputs [[C new] m]'),('mina','oo::object create ob\nputs [info object class ob]'))
c('mbody',('minc','proc p {} {set sum 0; set body {incr sum 1}; foreach q {1 2} $body; return $sum}\nputs [p]'),('minc','proc p {} {set sum 0; set body {incr sum 1}; if 1 $body; return $sum}\nputs [p]'))
c('mname',('minc','proc p {} {set long 2; set n long; puts [set $n]}\np'))
c('mjim',('minc','proc p {} {set d [dict create alpha 1]; dict with d {incr alpha}; return $d}\nputs [p]'))
c('minvalid',('min','puts "$a(b"'),('min','puts [expr {1 . 5}]'),('min','proc p {} {set e 1; puts "$e$e}"; p'))
