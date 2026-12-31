oo::class create A {
  method ping {} {return Ap}
  method onlya {} {return Aa}
}
oo::class create B {
  method ping {} {return Bp}
  method onlyb {} {return Bb}
}
oo::class create D {
  superclass A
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
  set r [A new]
  namespace eval :: $s
  return $r
}
proc mk1 {c s} {
  set r [A new]
  namespace eval :: $s
  return $r
}
oo::class create F2 {
  method mk2 {c s} {
    set r [D new]
    catch $s
    return $r
  }
}
set fac2 [F2 new]
foreach c {0 1} {
  catch {set o0 [mk0 $c [list return [A new]]]}
  if {[catch {$o0 onlya} e]} {puts "U1 bad"} else {puts "U1 $e"}
  if {[catch {$o0 ping} e]} {puts "U2 bad"} else {puts "U2 $e"}
  if {[catch {$o0 onlyd} e]} {puts "U3 bad"} else {puts "U3 $e"}
  if {[catch {[mk1 $c {return [B create ::v[incr ::cnt]]}] onlyb} e]} {puts "U4 bad"} else {puts "U4 $e"}
  if {[catch {[$::fac2 mk2 0 {return -code return [B new]}] ping} e]} {puts "U5 bad"} else {puts "U5 $e"}
  if {[catch {[mk1 $c {return -code return [D create ::v[incr ::cnt]]}] onlyb} e]} {puts "U6 bad"} else {puts "U6 $e"}
  set o6 [mk1 $c {if {$c} {return [B new]}}]
  if {[catch {$o6 nosuch} e]} {puts "U7 bad"} else {puts "U7 $e"}
}
