set cnt 0; set cfg {}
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
}
oo::class create F0 {
  method mk0 {c} {
    catch {set z [expr {$c + 1}]}
    if {[string equal $c 1]} {
      time {if {!$c} {return [my mk0b $c]}}
      D new
    } elseif {$c < 5} {
      foreach q {1 2} {
      if {[incr ::cnt] > 0 && $c} {
        eval {if {$c > 0 && 1} {return [self]}}
        try {
        if {$c} {
          if {$c == 1} {eval return [list [self]]}
          return [A new]
        }
        } finally {set z 2}
        foreach q {1 2} {
        if {$c > 0 && 1} {
          return [D new]
        }
        }
        set v2 [A new]
        return $v2
      }
      }
      foreach q {1 2} {
      if {[incr ::cnt] > 0 && $c} {
        eval $::cfg
        if {$c > 0 && 1} {
          switch -- $c {
          1 {
            foreach q {1 2} {
            if {[incr ::cnt] > 0 && $c} {
              time $::cfg
              if {$c} {
                namespace eval :: {set zz 3}
                switch -- $c {
                1 {
                  if {$c} {eval return [list [B new]]}
                  while {$c} {
                    return [A new]
                  }
                  set v2 [B new]
                  return $v2
                }
                default {set z 1}
                }
                return [my mk0b $c]
              }
              if {!$c} {
                while {[string equal $c 1]} {
                  catch {set z [expr {$c + 1}]}
                  return [B new]
                }
                return [self]
              }
              return [A create ::ob[incr ::cnt]]
            }
            }
            foreach q {1 2} {
            if {$c == 1} {
              if {!$c} {eval {return [self]}}
              catch {set z [expr {$c + 1}]}
              return [B new]
            }
            }
            set r [A new]
            set r2 $r
            return $r2
          }
          default {set z 1}
          }
          return [D new]
        }
        return [B new]
      }
      }
      return [self]
    } else {A new}
  }
  method mk0b {c} {D new}
  method ping {} {return F}
}
oo::class create G0 {
  superclass F0
  method mk0 {c} {
    if {$c} {return [next $c]}
    A new
  }
}
set fac0 [G0 new]
proc mk1 {c} {
  time {if {$c eq "1"} {return [D new]}}
  return [B new]
}
proc use {x} {$x ping}
foreach c {0 1} {
  if {[catch {set o [mk1 $c]; use $o} e]} {puts "U1 bad"} else {puts "U1 $e"}
  if {[catch {[$::fac0 mk0 $c] ping} e]} {puts "U2 bad"} else {puts "U2 $e"}
  set o [mk1 0]
  if {[catch {$o onlyd} e]} {puts "U3 bad"} else {puts "U3 $e"}
  if {[catch {$o onlyb} e]} {puts "U4 bad"} else {puts "U4 $e"}
  if {[catch {$o ping} e]} {puts "U5 bad"} else {puts "U5 $e"}
  set o [mk1 $c]
  if {[catch {$o onlya} e]} {puts "U6 bad"} else {puts "U6 $e"}
  if {[catch {$o onlyb} e]} {puts "U7 bad"} else {puts "U7 $e"}
  if {[catch {$o ping} e]} {puts "U8 bad"} else {puts "U8 $e"}
  if {[catch {set o [$::fac0 mk0 1]; use $o} e]} {puts "U9 bad"} else {puts "U9 $e"}
}
