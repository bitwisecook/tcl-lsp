
if [_] {
  foreach b {1 2} {}
  for {} {} {} {}


while {} {::tcltest::test in-1 d -body set a [expr $a+2]; append a [join {a b} -] -match rec -result {}; catch {incr b 2; puts "Q:[expr {}]"} m; incr i}
}; if [_] {}
