package require tcltest
namespace eval ::pathTarget {}
namespace eval ::nativeTest {
    namespace path ::pathTarget
    puts [list before [namespace which -command test]]
    puts [list relative [catch {namespace import tcltest::*} why] $why]
    namespace import ::tcltest::*
    puts [list imported [namespace which -command test] [namespace origin test]]
    puts [list absolute-global [namespace which -command ::test]]
}
namespace eval ::nativeTest {puts [list reopened [namespace which -command test]]}
puts [list root [namespace which -command test]]
namespace eval ::nativeTest {
    namespace forget ::tcltest::*
    puts [list forgotten [namespace which -command test]]
}
namespace eval ::shadow {
    proc test args {return user}
    puts [list collision [catch {namespace import ::tcltest::*} why] $why [test]]
}
