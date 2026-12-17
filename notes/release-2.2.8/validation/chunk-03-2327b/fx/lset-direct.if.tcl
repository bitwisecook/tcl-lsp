proc p {c} {
  set x [expr {$c*2}]
  if {$c} {
    lset x 0 8
    puts "x=$x"
  } else {
    puts none
  }
}
foreach a {0 1 5} {puts [list $a [catch {p $a} r] $r]}
