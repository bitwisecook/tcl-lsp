proc p {c} {
  set x [expr {$c*2}]
  if {$c} {
    foreach a {1 2} b {3 4} {set x $a$b}
    puts "x=$x"
  } else {
    puts none
  }
}
foreach a {0 1 5} {puts [list $a [catch {p $a} r] $r]}
