set cnt 0; set cfg {set z 5}
oo::class create B {
  method ping {} {return Bping}
  method onlyb {} {return Bonlyb}
}
oo::class create A {
  method ping {} {return Aping}
  method onlya {} {return Aonlya}
  self forward new B new
  self method spawn {} {return [my new]}
}
oo::class create D {
  method onlyd {} {return Donlyd}
  method ping {} {return Dping}
  method onlya {} {return Donlya}
}
oo::class create F0 {
  method mk0 {c} {
    set v2 [my mk0b $c]
    return $v2
  }
  method mk0b {c} {B new}
  method ping {} {return F}
}
set fac0 [F0 new]
proc use {x} {$x ping}
foreach c {0 1} {
  if {[catch {[A spawn] nosuch} e]} {puts "U1 bad"} else {puts "U1 $e"}
  if {[catch {[A spawn] onlyd} e]} {puts "U2 bad"} else {puts "U2 $e"}
  if {[catch {set o [$::fac0 mk0 0]; if {[info object isa typeof $o A]} {$o onlya} elseif {[info object isa typeof $o B]} {$o onlyb} else {$o onlyd}} e]} {puts "U3 bad"} else {puts "U3 $e"}
}
