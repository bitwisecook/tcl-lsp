package require tcltest
namespace eval ::f {
    proc test args {return user}
    namespace import -force ::tcltest::*
    puts [list forced [namespace origin test]]
}
namespace eval ::u {
    proc test args {return user}
    puts [list unforced [catch {namespace import ::tcltest::*} m] $m [namespace origin test] [namespace which -command testConstraint]]
}
namespace eval ::g {
    namespace import ::tcltest::test*
    puts [list glob [namespace origin testConstraint] [namespace which -command cleanupTests]]
}
namespace eval ::q {
    namespace import ::tcltest::*
    namespace forget test
    puts [list bare-forget [namespace which -command test] [namespace which -command testConstraint]]
}
namespace eval ::p {
    namespace import ::tcltest::*
    proc test args {return user}
    puts [list proc-after [namespace origin test] [test]]
}
namespace import tcltest::test
puts [list relative-top [namespace origin test]]
