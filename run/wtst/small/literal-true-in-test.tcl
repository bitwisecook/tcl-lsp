package require tcltest
::tcltest::test t-1 d -body {
  if {1 * true} {puts yes}
} -result {}
