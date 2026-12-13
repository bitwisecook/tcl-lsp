package require tcltest
namespace eval ::nativeTest {
    proc test {args} {return local}
    namespace import ::tcltest::*
    test after {local command} -body {set x 1} -result 1
}
