set cnt 0
oo::class create A {
  method ping {} {return Aping}
  method onlya {} {return Aonlya}
  self {method new {} {B new}}
}
oo::class create B {
  method ping {} {return Bping}
  method onlyb {} {return Bonlyb}
}
oo::class create D {
  superclass A
  method onlyd {} {return Donlyd}
  method ping {} {return Dping}
  method onlya {} {return Donlya}
}
oo::class create F0 {
  method mk0 {c} {
    try {
    if {$c > 0 && 1} {error e}
      if {$c > 0 && 1} {
        set v2 [self]
        return $v2
      }
      if {$c == 1} {
        A create ::ob[incr ::cnt]
      } elseif {$c < 5} {
        catch {set z [expr {$c + 1}]}
        return [D create ::ob[incr ::cnt]]
      } else {A new}
    } on error {} {
      set v1 [D create ::ob[incr ::cnt]]
      return $v1
    }
  }
  method mk0b {c} {A new}
  method ping {} {return F}
}
oo::class create G0 {
  superclass F0
  method mk0 {c} {
    if {$c == 1} {return [next $c]}
    B new
  }
}
set fac0 [F0 new]
proc mk1 {c} {
  return [A new]
}
oo::class create F2 {
  method mk2 {c} {
    if {[incr ::cnt] > 0 && $c} {
      switch -- $c {
      1 {
        set z [string length $c]
        set v2 [$::fac0 mk0 $c]
        return $v2
      }
      default {set z 1}
      }
      return [mk1 $c]
    }
    if {$c eq "1"} {
      if {$c eq "1"} {
        return [D create ::ob[incr ::cnt]]
      }
      set v1 [mk1 $c]
    } else {
      mk1 $c
    }
  }
  method mk2b {c} {A new}
  method ping {} {return F}
}
set fac2 [F2 new]
proc use {x} {$x ping}
foreach c {0 1} {
  if {[catch {set o [$::fac2 mk2 0]; $o onlyb} e]} {puts "U1 bad"} else {puts "U1 $e"}
  if {[catch {set o [mk1 1]; use $o} e]} {puts "U2 bad"} else {puts "U2 $e"}
  if {[catch {set o [mk1 $c]; if {[info object isa typeof $o A]} {$o onlya} elseif {[info object isa typeof $o B]} {$o onlyb} else {$o onlyd}} e]} {puts "U3 bad"} else {puts "U3 $e"}
  set o [mk1 0]
  if {[catch {$o onlyb} e]} {puts "U4 bad"} else {puts "U4 $e"}
  if {[catch {$o onlyd} e]} {puts "U5 bad"} else {puts "U5 $e"}
  if {[catch {$o nosuch} e]} {puts "U6 bad"} else {puts "U6 $e"}
  if {[catch {set o [$::fac2 mk2 1]; $o onlyb} e]} {puts "U7 bad"} else {puts "U7 $e"}
}
