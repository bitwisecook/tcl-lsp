proc p {c} {
  set x [expr {$c*2}]
  switch -- $c {
    1 {
      set s [format %s [set x 3]]
      puts "x=$x"
    }
    5 { puts five }
    default { puts none }
  }
}
foreach a {0 1 5} {puts [list $a [catch {p $a} r] $r]}
