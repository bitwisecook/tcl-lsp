proc p {c} {
  set x [expr {$c*2}]
  if {$c} {
    for {set i 0} {$i < 2} {incr i} {if {$i} {incr x 10}}
    puts "x=$x"
  } else {
    puts none
  }
}
foreach a {0 1 5} {puts [list $a [catch {p $a} r] $r]}
