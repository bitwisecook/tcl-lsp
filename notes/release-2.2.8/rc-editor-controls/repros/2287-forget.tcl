package require tcltest
namespace eval ::nativeTest {
    namespace import ::tcltest::*
    namespace forget ::tcltest::test
    test after {forgotten import} -body {set x 1} -result 1
}
