proc p {c} {
  set x [expr {$c*2}]
  switch -- $c {
    1 { catch {incr x}; puts "a$x" }
    2 { puts "b$x" }
    default { puts none }
  }
}
foreach a {0 1 2} {p $a}
