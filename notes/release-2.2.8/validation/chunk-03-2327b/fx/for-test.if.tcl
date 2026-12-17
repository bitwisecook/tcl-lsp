proc p {c} {
  set x [expr {$c*2}]
  if {$c} {
    for {set i 0} {[incr x] < 5} {incr i} {}
    puts "x=$x"
  } else {
    puts none
  }
}
foreach a {0 1 5} {puts [list $a [catch {p $a} r] $r]}
