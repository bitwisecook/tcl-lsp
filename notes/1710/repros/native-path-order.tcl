proc ::factory args {return root}
namespace eval ::shim {proc factory args {return first}}
namespace eval ::other {proc factory args {return second}}
namespace eval ::app {
    proc delayed {} {factory}
    namespace path {::shim ::other}
    puts [list bare [factory] qualified [::factory] via_proc [delayed]]
    namespace path {}
    puts [list reset [factory] via_proc [delayed]]
}
