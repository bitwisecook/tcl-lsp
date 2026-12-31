set cnt 0; set cfg {set z 5}
oo::class create A {
  method ping {} {return Aping}
  method onlya {} {return Aonlya}
}
oo::class create B {
  method ping {} {return Bping}
  method onlyb {} {return Bonlyb}
}
oo::class create D {
  superclass B
  method onlyd {} {return Donlyd}
  method ping {} {return Dping}
  method onlya {} {return Donlya}
  self forward new B new
  self method spawn {} {return [my new]}
}
proc mk0 {c} {
  subst {[set z 4]}
  foreach q {1 2} {
  if {$c eq "1"} {
    subst {[set z 4]}
    return [D new]
  }
  }
  if {$c} {
    set s {return [D spawn]}
    if {$c > 0 && 1} {uplevel 1 $s}
    return [D spawn]
  }
  if {$c eq "1"} {
    while {[incr ::cnt] > 0 && $c} {
      return [D spawn]
    }
    return [B new]
  } elseif {$c < 5} {
    if {!$c} {
      after 0 {set zz 1}
      return [B new]
    } else {
      after 0 {set zz 1}
      while {!$c} {
        if {!$c} {
          catch $::cfg
          set z [string length $c]
          return [D spawn]
        }
        return [A new]
      }
      if {[string equal $c 1]} {
        eval {if {$c} {return [D new]}}
        foreach q {1 2} {
        if {$c eq "1"} {
          time $::cfg
          return [D spawn]
        }
        }
        if {$c} {
          eval $::cfg
          if {$c == 1} {
            eval {set z 3}
            if {[string equal $c 1]} {
              return [A new]
            }
            set z [string length $c]
            return [B new]
          }
          return [A new]
        }
        return [A create ::ob[incr ::cnt]]
      }
      return [D spawn]
    }
  } else {A new}
}
proc use {x} {$x ping}
foreach c {0 1} {
  set o [mk0 $c]
  if {[catch {$o nosuch} e]} {puts "U1 bad"} else {puts "U1 $e"}
  if {[catch {$o onlyb} e]} {puts "U2 bad"} else {puts "U2 $e"}
  if {[catch {$o onlya} e]} {puts "U3 bad"} else {puts "U3 $e"}
  if {[catch {[D spawn] onlyb} e]} {puts "U4 bad"} else {puts "U4 $e"}
  if {[catch {[D spawn] nosuch} e]} {puts "U5 bad"} else {puts "U5 $e"}
}
