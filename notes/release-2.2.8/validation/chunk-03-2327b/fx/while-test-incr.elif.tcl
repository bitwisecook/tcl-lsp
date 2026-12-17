proc p {c} {
  set x [expr {$c*2}]
  if {$c == 5} {
    puts five
  } elseif {$c} {
    set i 0; while {[incr x] < 6 && $i < 3} {incr i}
    puts "x=$x"
  } else {
    puts none
  }
}
foreach a {0 1 5} {puts [list $a [catch {p $a} r] $r]}
