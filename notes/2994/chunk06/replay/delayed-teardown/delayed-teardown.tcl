oo::class create K {method alpha {} {return hit}}
namespace eval shim {
    K create ::shim::obj
    namespace eval ::app {
        namespace path ::shim
        namespace delete ::shim
        puts [obj alpha]
    }
}
namespace eval app {obj alpha}
