### s1
proc f {} {array set d {a 1 b 2}; return [expr {$d(a) < $d(b)}]}
puts [f]
### s2
proc f {} {array set d {a 1 b 2}; return [expr {$d(a) == $d(b)}]}
puts [f]
### s3
proc f {} {array set d {a 1 b 2}; return [expr {$d(a) - $d(b)}]}
puts [f]
### s4
proc f {} {array set d {a 6 b 2}; return [expr {$d(a) / $d(b)}]:[expr {$d(a) ^ $d(b)}]:[expr {$d(a) % $d(b)}]}
puts [f]
### s5
proc f {i j} {array set d {a 1 b 2}; if {$d($i) != $d($j)} {puts ne} else {puts eq}; puts [expr {$d($i) >= $d($j)}]}
f a b
### s6
proc f {} {array set d {a 1 b 0}; puts [expr {$d(a) && $d(b)}][expr {$d(b) || $d(a)}][expr {$d(a) ? $d(a) : $d(b)}]}
f
### s7
proc f {x} {array set d {a 1 b 2}; set y [expr {$d(a) & $d(b)}]; set z [expr {$d(a) | $d(b)}]; puts $y$z; while {$d(a) < $d(b)} {incr d(a)}; puts $d(a)}
f 1
### s8
proc f {} {set d(a) 1; set d(b) 2; puts [expr {$d(a) eq $d(b)}][expr {$d(a) ne $d(b)}][expr {!($d(a) == $d(b))}]}
f
### s9
namespace eval N {variable a 1; variable b 2}
puts [expr {$N::a < $N::b}][expr {${N::a} == ${N::b}}]
### s10
proc f {x} {puts [expr {$x < $x}][expr {$x - $x}][expr {$x == $x}]}
f 3
### s11
proc f {} {array set d {a 1 b 2}; puts [expr {$d(a)*$d(a)+$d(b)*$d(b)}][expr {$d(a) ** 2}][expr {$d(a) << $d(b)}]}
f
### s12
proc f {} {array set d {a 1 b 2}; puts [expr {$d(a) in $d(b)}][expr {$d(a) in $d(a)}][expr {$d(a) > 0 && $d(b) > 0}][expr {$d(a) == 1 || $d(b) == 1}]}
f
### s13
array set d {a 1 b 2}
puts [expr {$d(a) < $d(b)}][expr {$d(a) + $d(b) - $d(a)}]
### i1
proc f {} {array set d {a x b 2}; set d(b) 3; puts [expr {$d(b) + 1 + 2}]; puts [expr {$d(b) + 0}]; puts [catch {expr {$d(a) * 1}}]}
f
### i2
proc f {n} {set d(b) 9; set d(a) [expr {$n % 7}]; if {$d(a) < $d(b)} {return less}; return more}
puts [f 3]
### i3
proc f {k v} {set d(b) 9; set d($k) $v; return [catch {expr {$d(b) * 1}} m]$m}
puts [f b 0x10][f b x][f c 4]
### i4
proc f {n} {set a 1; set d(b) 2; set d(c) 3; set r [expr {$d(b) * $d(b)}]; return $r[expr {$d(b) != $d(c)}][expr {$d(c) >= $d(c)}]}
puts [f 3]
### i5
proc f {i} {set d(1) 5; set d(2) 6; puts [expr {$d([incr i]) - $d([incr i])}]; puts [expr {$d($i) - $d($i)}]}
f 0
### i6
proc g {n} {upvar 1 $n d; if {$d(x) < $d(y)} {return less}; return more}
set q(x) 1; set q(y) 2; puts [g q]
### i7
proc f {} {set d(a) 1; set d(b) 2; if {$d(a) == 1 && $d(b) == 2} {return ok}; return no}
puts [f]
### i8
proc f {} {set d(a) 1; set d(b) 2; if {$d(a) < 3 && $d(b) > 3} {return no}; if {$d(a) == 1 || $d(b) == 1} {puts or}; return ok}
puts [f]
### i9
proc f {n} {set d(b) 9; set d(a) [expr {$n % 7}]; return [expr {!($d(a) < $d(b))}][expr {$d(a) <= $d(b)}][expr {$d(a) - $d(b)}][expr {$d(a) / $d(b)}][expr {$d(a) % $d(b)}][expr {$d(a) ^ $d(b)}][expr {$d(a) & $d(b)}][expr {$d(a) | $d(b)}][expr {$d(a) == $d(b) ? 1 : 2}]}
puts [f 3]
### i10
proc f {} {set d(a) 1; set d(b) 5; set d(a) [expr {$d(b) + 1}]; return $d(a)}
puts [f]
### i11
proc f {} {set k x; set d(x) 0; set d(y) 1; if {$d($k)} {puts $k}; puts z}
f
### i12
proc f {n} {array set d {x 0 y 1}; set k [string range $n 0 end]; if {$d($k)} {puts $k}; puts z}
f y
### i13
proc f {n} {set x $n; return [expr {${x} < $x}][expr {$x eq ${x}}]}
puts [f 3]
