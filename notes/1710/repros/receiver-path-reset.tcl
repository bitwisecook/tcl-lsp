oo::class create A {method alpha {} {return alpha}}
oo::class create B {method beta {} {return beta}}
A create obj
namespace eval shim {}
B create ::shim::obj
namespace eval app {
    namespace path ::shim
    ::obj alpha
    puts [::obj alpha]
    namespace path {}
    obj alpha
    puts [obj alpha]
}
