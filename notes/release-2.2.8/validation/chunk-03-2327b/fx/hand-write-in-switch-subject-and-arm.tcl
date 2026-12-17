proc p {c} {
  set x [expr {$c*2}]
  switch -- $c {
    0 { puts zero }
    1 { switch -- [incr x] { 3 { puts "three" } default { puts "x=$x" } } }
    default { puts "x=$x" }
  }
}
foreach a {0 1 2} {p $a}
