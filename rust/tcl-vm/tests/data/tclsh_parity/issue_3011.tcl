# #3011: Recheck runtime numeric and list value conversions in Tcl commands
proc t script {
    set code [catch {uplevel #0 $script} msg]
    puts "$script => $code $msg"
}
set one 1.0; set tenth 0.1
foreach p {0 1 5 6 12 15 16 17 18 -1 abc {} 0x10 1.0 { 7 }} {
    t [list set tcl_precision $p]
    t {expr {$one/3}}; t {expr {$one*1e20}}; t {expr {$tenth+0.2}}; t {expr {$one*123456789.125}}
}
catch {set tcl_precision 6}
set d [expr {2.0/3}]
puts [list $d [string length $d] "x$d" [lindex $d 0]]
catch {set tcl_precision 12}
puts [list $d [expr {$d}] [expr {$d + 0}] [string length $d]]
catch {set tcl_precision 17}
puts [list $d [expr {$d + 0}]]
set child [interp create]; puts [$child eval {catch {set tcl_precision} m; set m}]; $child eval {catch {set tcl_precision 4}}
puts [list [catch {set tcl_precision} m] $m [$child eval {expr {1.0/3}}]]
set safe [interp create -safe]; puts [$safe eval {list [catch {set tcl_precision 3} m] $m}]
catch {unset tcl_precision}; set three 3; t {expr {1.0 / $three}}; t {set tcl_precision}
catch {set tcl_precision 0}
foreach list {{a {b c} d} "a \{b" {a "b c"d} "a\nb" {a\ b c} {{a}b} {} { }} {
    t [list foreach x $list {puts -nonewline <$x>}]
    t [list foreach {x y} $list z {1 2 3} {puts -nonewline <$x,$y,$z>}]
}
t {foreach {} {1 2} {}}; t {foreach x}; t {foreach x {1 2} y {} {puts $x$y}}; t {foreach "a \{b" {1} {}}
set n 0x10; incr n; puts $n; set n " 5 "; incr n; puts $n; set n 1.50; puts [expr {$n}][expr {$n + 0}]$n
set n 007; puts [expr {$n + 0}]$n[string length $n]; set n 1e3; puts [list $n [expr {$n}] [expr {$n * 1}] $n]
set l [list 1 2.50 0x1F 1e2]; foreach v $l {lappend o [expr {$v + 0}] $v}; puts $o; puts $l; puts [lsort -real $l]
set l "1  2   3"; foreach v $l {}; puts $l; puts [lindex $l 1]$l; lappend l 4; puts $l
t {expr {int(3.9)}}; t {expr {double(3)}}; t {expr {"0x10" + 0}}; t {expr {"1_000" + 0}}; t {expr {-0.0}}; t {expr {1e400}}; t {format %.3f 2}; t {format %d 0x1f}; t {format %d 1.5}
