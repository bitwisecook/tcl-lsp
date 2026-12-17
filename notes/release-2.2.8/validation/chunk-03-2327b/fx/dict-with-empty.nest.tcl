proc p {c} {
  set x [expr {$c*2}]
  if {$c} {
    if {$c > 0} {
      set d {x 5}; dict with d {}
    }
    puts "x=$x"
  } else {
    puts none
  }
}
foreach a {0 1 5} {puts [list $a [catch {p $a} r] $r]}
