### r1
proc p {} {set l abc; foreach q $l {puts <$q>}}
p
proc p2 {} {set n 2; incr n; foreach x $n {puts <$x>}}
p2
### r2
proc p {a} {if {[string length $a;] == 0} {return e}; return f}
puts [p {}][p b]
### r3
proc p {a} {set x -1.50; if {$a ne $x} {puts yes} else {puts no}}
p -1.50; p -1.5
proc q {a} {set x -0x10; puts [expr {$a eq $x}]}
q -0x10; q -16
proc s {a} {set x " 5 "; puts [expr {$a eq $x}]}
s 5; s { 5 }
proc t {a} {set x +5; puts [expr {$a < $x}]}
t ,a; t 4
### r4a
proc p {c y} {if {$c} {set x 0x10} else {set x 010}; set r [expr {($y ? $x + 0 : 3) eq "16"}]; puts $r}
p 1 1; p 0 1
### r4b
proc p {c} {if {$c} {set x 010} else {set x 0x10}; set r [expr {($x + 0) < "2x"}]; puts $r}
p 1; p 0
### r5
proc p {} {set a 5; unset a; if {$a && 0} {return a}; return b}
puts [catch p m]:$m
proc q {} {set a 5; unset a; set r [expr {$a * 0}]; return $r}
puts [catch q m]:$m
proc s {c} {set a 5; if {$c} {unset a}; set r [expr {$a == $a}]; return $r}
puts [catch {s 1} m]:$m
### r6
proc f {} {puts called; return 0}
proc p {} {if {1} {puts a} elseif [f] {puts b}}
p
### r6b
proc p {} {set x 0; if {[set x 1] == 5} {puts a} elseif $x==1 {puts yes} else {puts no}}
p
### r7
proc p {} {set l "a\x1ab"; puts "x$l"}
p
### r7b
proc e {x} {puts [string length $x][string match *\r* $x]}
proc p {} {set l "a\rb"; e "x$l"; e $l}
p
### r8in
proc p {} {set k "a \{ b"; if {1 in $k} {return y}; return n}
puts [catch p m]:$m
### r8name
proc p {} {set l {a b}; set v l; foreach $v {1 2} {}; puts "$l $l"}
p
