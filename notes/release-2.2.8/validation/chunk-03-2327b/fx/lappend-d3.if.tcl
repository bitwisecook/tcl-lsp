proc p {c} {
  set x [expr {$c*2}]
  if {$c} {
    if {1} {catch {foreach a 1 {lappend x q}}}
    puts "x=$x"
  } else {
    puts none
  }
}
foreach a {0 1 5} {puts [list $a [catch {p $a} r] $r]}
