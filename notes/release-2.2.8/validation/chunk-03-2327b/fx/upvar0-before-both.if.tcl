proc p {c} {
  set x [expr {$c*2}]
  if {$c} {
    upvar 0 x y; foreach q {1} {append y z}
    puts "x=$x"
  } else {
    puts none
  }
}
foreach a {0 1 5} {puts [list $a [catch {p $a} r] $r]}
