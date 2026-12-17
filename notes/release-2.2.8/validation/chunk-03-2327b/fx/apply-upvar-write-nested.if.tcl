proc p {c} {
  set x [expr {$c*2}]
  if {$c} {
    apply {{v} {upvar 1 x y; if {1} {incr y $v}}} 7
    puts "x=$x"
  } else {
    puts none
  }
}
foreach a {0 1 5} {puts [list $a [catch {p $a} r] $r]}
