package require tcltest
namespace import ::tcltest::*
test a b {-body {string length} -result 3}
test a2 b {
  -setup {set q 1}
  -body {set q; string length}
  -result 1
}
