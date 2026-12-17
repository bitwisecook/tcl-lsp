proc p {c} {
  set x [expr {$c*2}]
  if {$c} {
    set y 0; upvar 0 y w; set w 5
    puts "x=$x"
  } else {
    puts none
  }
}
foreach a {0 1 5} {puts [list $a [catch {p $a} r] $r]}
