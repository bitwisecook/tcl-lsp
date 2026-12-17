proc p {c} {
  set x [expr {$c*2}]
  if {$c} {
    if {$c > 0} {
      if {1} {catch {while {1} {lset x 0 9; break}}}
    }
    puts "x=$x"
  } else {
    puts none
  }
}
foreach a {0 1 5} {puts [list $a [catch {p $a} r] $r]}
