oo::class create A {
  method ping {} {return Ap}
  method onlya {} {return Aa}
}
oo::class create B {
  method ping {} {return Bp}
  method onlyb {} {return Bb}
}
oo::class create D {
  method ping {} {return Dp}
  method onlyd {} {return Dd}
}
set cnt 0; set nm r; set k0 0
proc nameof {} {return r}
proc setin {n v} {uplevel 1 [list set $n $v]; return 1}
proc setup {n v} {upvar 1 $n x; set x $v; return 1}
proc quiet {args} {return 0}
proc remake {p k} {$p destroy; $k create $p}
set scr {set r [B new]}
proc mk0 {c s} {
  set r [D create ::u[incr ::cnt]]
  time $s
  return $r
}
proc mk1 {c} {
  set n [nameof]
  set r [D new]
  while {[string length [set $n [B new]]] && $c} {set c 0}
  return $r
}
foreach c {0 1} {
  set o0 [mk1 1]
  if {$c} {$o0 destroy; D create $o0}
  if {[catch {$o0 onlyd} e]} {puts "U1 bad"} else {puts "U1 $e"}
  set o1 [mk0 0 {quiet [B new]}]
  if {[catch {$o1 onlyd} e]} {puts "U2 bad"} else {puts "U2 $e"}
  if {[catch {$o1 nosuch} e]} {puts "U3 bad"} else {puts "U3 $e"}
  if {[catch {$o1 onlyb} e]} {puts "U4 bad"} else {puts "U4 $e"}
  if {[catch {[mk1 1] nosuch} e]} {puts "U5 bad"} else {puts "U5 $e"}
  if {[catch {[mk0 1 {return [D new]}] onlyd} e]} {puts "U6 bad"} else {puts "U6 $e"}
  if {[catch {[mk0 1 {setin r [B create ::v[incr ::cnt]]}] onlyd} e]} {puts "U7 bad"} else {puts "U7 $e"}
}
