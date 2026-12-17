proc p {c} {
  set x [expr {$c*2}]
  if {$c} {
    if {$c > 0} {
      for {set x 5} {$x < 7} {incr x} {}
    }
    puts "x=$x"
  } else {
    puts none
  }
}
foreach a {0 1 5} {puts [list $a [catch {p $a} r] $r]}
