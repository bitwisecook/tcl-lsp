# An expression writes a number anew, and a coroutine reads numbers as its callers do.
proc t c {if {[catch {uplevel 1 $c} m]} {puts "$c -> E $m"} else {puts "$c -> <$m>"}}
foreach v {0x10 " 5 " 1.50 1e3 +7 007 0b11 0o17 true yes 1_000 08 abc "" 1e400 0x1p3 .5 5. -0 -0.0 NaN Inf 1e-400 "1 2" 12345678901234567890 00.10} {
 t {expr $v}; t {expr {$v}}; t {expr {1?$v:2}}; t {expr {[set v]}}; t {expr {"$v"}}; t {expr {($v)}}
}
t {expr {0x10}}; t {expr {1.50}}; t {expr {"0x10"}}; t {expr {{0x10}}}; t {expr 1.50}; t {expr {+0x10}} ; t {expr {1e3}}
proc p v {expr {$v}}; puts [p 0x10]; proc p v {set x [expr {$v}]; list $x $v}; puts [p 0x10]; puts [p 1.50]
proc numbers {} {
    foreach e {010+1 0o17 1/3.0 {1+"a"} 08.5} {puts "$e: [catch {expr $e} m] $m"}
    puts [catch {regexp {a\z} a} m]$m
    puts [list [string is integer 1_0] [format %d 010]]
}
numbers
if {[info commands coroutine] ne ""} {coroutine cc numbers}
proc condition c {puts "$c: [catch {uplevel 1 $c} m] $m"}
set x NaN
if {[package vcompare [info tclversion] 8.6] >= 0} {
    condition {if {$x} {}}
    condition {if $x {}}
    condition {while {$x} {}}
    condition {for {} {$x} {} {}}
    condition {expr {$x ? 1 : 0}}
    condition {expr {$x && 1}}
}
