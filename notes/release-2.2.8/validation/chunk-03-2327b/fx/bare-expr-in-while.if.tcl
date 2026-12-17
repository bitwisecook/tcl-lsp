proc p {c} {
  set x [expr {$c*2}]
  if {$c} {
    set i 0; while {$i < 2} {expr {[incr x]}; incr i}
    puts "x=$x"
  } else {
    puts none
  }
}
foreach a {0 1 5} {puts [list $a [catch {p $a} r] $r]}
