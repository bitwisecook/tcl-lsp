proc p {c} {
  set x [expr {$c*2}]
  if {$c} {
    if {1} {switch -regexp -matchvar x -- abc {b {puts hit}}}
    puts "x=$x"
  } else {
    puts none
  }
}
foreach a {0 1 5} {puts [list $a [catch {p $a} r] $r]}
