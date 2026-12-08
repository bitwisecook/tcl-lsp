proc h1 args { return "h1:$args" }
proc h2 args { return "h2:$args" }
proc unknown args { return "u:$args" }
proc p {} { nosuch x }
puts [p]
namespace unknown h1
puts [p]
namespace unknown h2
puts [p]
namespace unknown {}
puts [p]
proc q {} {
    set r {}
    lappend r [nosuch 1]
    namespace unknown h1
    lappend r [nosuch 2]
    namespace unknown h2
    lappend r [nosuch 3]
    namespace unknown {}
    lappend r [nosuch 4]
}
puts [q]
puts [q]
