proc p {c} {
  set x [expr {$c*2}]
  if {$c} {
    if {$c > 0} {
      switch -- a {a {set x 11} default {}}
    }
    puts "x=$x"
  } else {
    puts none
  }
}
foreach a {0 1 5} {puts [list $a [catch {p $a} r] $r]}
