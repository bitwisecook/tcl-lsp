proc p {c} {
  set x [expr {$c*2}]
  if {$c} {
    dict for {x v} {a 1 b 2} {}
    puts "x=$x"
  } else {
    puts none
  }
}
foreach a {0 1 5} {puts [list $a [catch {p $a} r] $r]}
