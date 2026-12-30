if [_] {
  foreach b {} {}
while {} {::tcltest::test in-1 d -body set a [expr $a+2]; append a [join {} -] -match rec -result {}; catch {incr b 2; puts "Q:[expr {}]"} incr i}
}; if [_] {}
