proc p {c} {
  set x [expr {$c*2}]
  if {$c == 5} {
    puts five
  } elseif {$c} {
    uplevel #0 {set x 5}
    puts "x=$x"
  } else {
    puts none
  }
}
foreach a {0 1 5} {puts [list $a [catch {p $a} r] $r]}
