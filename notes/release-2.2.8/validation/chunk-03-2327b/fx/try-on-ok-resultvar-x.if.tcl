proc p {c} {
  set x [expr {$c*2}]
  if {$c} {
    try {expr 5} on ok {x} {}
    puts "x=$x"
  } else {
    puts none
  }
}
foreach a {0 1 5} {puts [list $a [catch {p $a} r] $r]}
