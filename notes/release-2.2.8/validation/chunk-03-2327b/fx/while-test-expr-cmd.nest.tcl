proc p {c} {
  set x [expr {$c*2}]
  if {$c} {
    if {$c > 0} {
      set i 0; while {[expr {[incr x] < 6}]} {incr i}
    }
    puts "x=$x"
  } else {
    puts none
  }
}
foreach a {0 1 5} {puts [list $a [catch {p $a} r] $r]}
