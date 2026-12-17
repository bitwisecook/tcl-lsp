proc p {c} {
  set x [expr {$c*2}]
  if {$c} {
    if {1} {foreach a 1 {lset x 0 9}}
    puts "x=$x"
  } else {
    puts none
  }
}
foreach a {0 1 5} {puts [list $a [catch {p $a} r] $r]}
