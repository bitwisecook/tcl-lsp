proc p {c} {
  set x [expr {$c*2}]
  if {$c} {
    dict for {k v} {a 1} {set x $v}
    puts "x=$x"
  } else {
    puts none
  }
}
foreach a {0 1 5} {puts [list $a [catch {p $a} r] $r]}
