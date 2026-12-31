set cnt 0; set cfg {set z 5}
oo::class create D {
  method onlyd {} {return Donlyd}
}
oo::class create A {
  method ping {} {return Aping}
  method onlya {} {return Aonlya}
  self forward new B new
  self method spawn {} {return [my new]}
}
oo::class create B {
  method ping {} {return Bping}
  method onlyb {} {return Bonlyb}
}
oo::class create F0 {
  method mk0 {c} {
    if {$c eq "1"} {
      catch {set z 3}
      if {!$c} {
        if {[incr ::cnt] > 0 && $c} {
          set s {return [D new]}
          if {[string equal $c 1]} {uplevel 1 $s}
          return [D new]
        }
        return [B new]
      }
      return [B create ::ob[incr ::cnt]]
    }
    try {
    if {!$c} {error e}
      eval $::cfg
      catch {set z [expr {$c + 1}]}
      try {
      if {$c eq "1"} {error e}
        my mk0b $c
      } on error {} {
        return [A new]
      }
    } on error {} {
      set s {return [A new]}
      if {$c == 1} $s
      foreach q {1 2} {
      if {$c == 1} {
        subst {[set z 4]}
        if {[string equal $c 1]} {
          if 1 $::cfg
          return [D new]
        }
        return [self]
      }
      }
      if {$c eq "1"} {
        eval {eval {set z 4}}
        D new
      } else {
        time $::cfg
        if {[string equal $c 1]} {
          return [A new]
        }
        my mk0b $c
      }
    }
  }
  method mk0b {c} {B new}
  method ping {} {return F}
}
oo::class create G0 {
  superclass F0
  method mk0 {c} {
    if {$c > 0 && 1} {return [next $c]}
    B new
  }
}
set fac0 [G0 new]
oo::class create F1 {
  method mk1 {c} {
    if 1 $::cfg
    switch $c {
    1 {
      try {
      if {!$c} {
        if {$c > 0 && 1} {foreach q {1} {eval {return [D new]}}}
        return [A new]
      }
      } finally {set z 2}
      try {
      if {[incr ::cnt] > 0 && $c} {error e}
        set s {return [$::fac0 mk0 1]}
        if {$c} {uplevel 1 $s}
        B new
      } on error {} {
        catch $::cfg
        try {
        if {[incr ::cnt] > 0 && $c} {
          after 0 {set zz 1}
          catch {set z [expr {$c + 1}]}
          return [$::fac0 mk0 $c]
        }
        } finally {set z 2}
        if {[incr ::cnt] > 0 && $c} {
          namespace eval :: $::cfg
          catch {set z [expr {$c + 1}]}
          return [A new]
        }
        return [A spawn]
      }
    }
    0 - 2 {
      set v2 [B new]
    }
    default {
    return [B new]
    }
    }
  }
  method mk1b {c} {D new}
  method ping {} {return F}
}
oo::class create G1 {
  superclass F1
  method mk1 {c} {
    if {$c == 1} {return [next $c]}
    A new
  }
}
set fac1 [F1 new]
proc use {x} {$x ping}
foreach c {0 1} {
  if {[catch {set o [A spawn]; use $o} e]} {puts "U1 bad"} else {puts "U1 $e"}
  if {[catch {set o [A spawn]; use $o} e]} {puts "U2 bad"} else {puts "U2 $e"}
  if {[catch {[$::fac1 mk1 1] onlyd} e]} {puts "U3 bad"} else {puts "U3 $e"}
  if {[catch {set o [A spawn]; if {[info object isa typeof $o A]} {$o onlya} elseif {[info object isa typeof $o B]} {$o onlyb} else {$o onlyd}} e]} {puts "U4 bad"} else {puts "U4 $e"}
  if {[catch {set o [$::fac0 mk0 $c]; $o ping} e]} {puts "U5 bad"} else {puts "U5 $e"}
  if {[catch {[A spawn] nosuch} e]} {puts "U6 bad"} else {puts "U6 $e"}
}
