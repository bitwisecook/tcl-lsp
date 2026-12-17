proc p {c} {
  set x [expr {$c*2}]
  switch -- $c {
    1 {
      for {set i 0} {$i < 2} {incr i} {if {$i} {incr x 10}}
      puts "x=$x"
    }
    5 { puts five }
    default { puts none }
  }
}
foreach a {0 1 5} {puts [list $a [catch {p $a} r] $r]}
