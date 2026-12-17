proc p {c} {
  set x [expr {$c*2}]
  if {$c} {
    set s [format %s [set x 3]]
    puts "x=$x"
  } else {
    puts none
  }
}
foreach a {0 1 5} {puts [list $a [catch {p $a} r] $r]}
