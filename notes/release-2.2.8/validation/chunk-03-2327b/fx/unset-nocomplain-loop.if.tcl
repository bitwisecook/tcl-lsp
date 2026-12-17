proc p {c} {
  set x [expr {$c*2}]
  if {$c} {
    foreach a 1 {unset -nocomplain x}
    puts "e=[info exists x]"
  } else {
    puts none
  }
}
foreach a {0 1 5} {puts [list $a [catch {p $a} r] $r]}
