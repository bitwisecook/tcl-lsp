proc b01 {x} {incr x}
proc b02 {x} {incr x $x}
proc b03 {x} {append x a}
proc b04 {x} {lappend x a}
proc b05 {} {set a(1) 2}
proc b06 {} {incr a(1)}
proc b07 {x} {incr a($x) $x}
proc b08 {x} {append a(1) $x}
proc b09 {x} {lappend a(1) $x}
proc b10 {x} {foo $x}
proc b12 {x} {while {$x} {foo}}
proc b13 {x} {set y $x}
proc b14 {x} {return $a(1)}
proc b15 {} {set i 0}
proc c01 {x} {while {$x} {}}
proc c02 {x} {for {} {$x} {} {}}
proc c03 {x} {global g}
proc c04 {x} {upvar 1 y z}
proc c06 {x} {unset x}
set x 3
foreach call {
    {b01 4} {b02 5} {b03 q} {b04 q} {b05} {b06} {b07 2} {b08 z} {b09 z}
    {b13 7} {b15} {c01 0} {c02 0} {c03 1} {c04 1} {c06 1}
} {
    puts "$call -> [catch $call r] $r"
}
proc foo {args} {return "foo $args"}
proc bar {} {return bar}
puts "b10 -> [b10 x]"
set n 2
proc dec {} {upvar 1 n n; incr n -1}
proc b12w {} {set n 2; while {[incr n -1] >= 0} {foo $n}; return $n}
puts "b12w -> [b12w]"
puts "b14 -> [catch b14 r] $r"
puts [catch {b10} r] 
puts $r
proc e1 {} {set a(1) 1; incr a}
proc e2 {x} {lappend x(1) [expr {$x + 1}]}
foreach c {e1 {e2 q}} {
    catch $c m o
    puts "$c: $m"
    puts "  stack: [dict get $o -errorstack]"
    puts "  info: [string map {\n |} $::errorInfo]"
}
