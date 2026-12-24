### n1
puts [catch {if {"NaN" || 2} {puts y}} m]:$m
### n2
puts [catch {set x NaN; if {$x || 1} {puts y}} m]:$m
### n3
puts [catch {set x NaN; puts [expr {$x && 0}]} m]:$m
### n4
proc f {} {set x NaN; if {$x * 1 || 1} {puts y}}
puts [catch f m]:$m
### n5
proc f {a} {set x [expr {double($a)}]; if {$x || 1} {puts y}}
puts [catch {f NaN} m]:$m
### n6
proc f {a} {set x [expr {abs($a)}]; if {$x || 1} {puts y}}
puts [catch {f NaN} m]:$m
### n7
proc f {a} {set x [expr {$a + 0.5}]; if {$x && 0} {puts y}; puts z}
puts [catch {f NaN} m]:$m
### n8
proc f {a} {set x [expr {-$a}]; if {$x && 0} {puts y}; puts z}
puts [catch {f NaN} m]:$m
### n9
proc f {a} {set x [expr {($a+1.0) > 2 ? 3 : 4}]; if {$x && 0} {puts y}; puts z}
puts [catch {f NaN} m]:$m
### n10
puts [catch {if {!"NaN" || 2} {puts y}} m]:$m
### n11
puts [expr {("NaN" == 1) || 2}]
### n12
proc f {a} {set x [expr {$a * 1.0}]; puts [expr {$x * 0}]}
puts [catch {f NaN} m]:$m
### n13
proc f {a} {set x [expr {inf}]; if {$x - $x && 0} {puts y}; puts z}
puts [catch {f NaN} m]:$m
### n14
proc f {a} {set x [expr {-$a}]; if {double($x) && 0} {puts y}; puts z}
puts [catch {f NaN} m]:$m
### n15
proc f {c} {if {$c} {set x NaN} else {set x 1.5}; set y $x; if {$y * 1 || 1} {puts y}}
puts [catch {f 1} m]:$m
### n16
proc f {c} {set y [expr {$c ? "NaN" : 1.5}]; if {$y * 1 || 1} {puts y}}
puts [catch {f 1} m]:$m
### n17
proc f {} {foreach y {NaN 1.5} {if {$y * 1 || 1} {puts y}}}
puts [catch {f} m]:$m
### n18
proc f {c} {set y [expr {$c ? "NaN" : 1.5}]; puts [expr {$y || 1}]}
puts [catch {f 1} m]:$m
### n19
proc f {} {set x NaN; return [expr {$x + 0}]}
puts [catch f m]:$m
### n20
proc f {n} {set s 1.5; for {set i 0} {$i < $n} {incr i} {set s [expr {$s * 1}]}; if {$s || 1} {puts [expr {$s * 1}]}}
puts [catch {f 2} m]:$m
