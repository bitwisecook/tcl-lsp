proc p {c} {
  set x [expr {$c*2}]
  switch -- $c {
    1 {
      regexp {(\d)} a1 x
      puts "x=$x"
    }
    5 { puts five }
    default { puts none }
  }
}
foreach a {0 1 5} {puts [list $a [catch {p $a} r] $r]}
