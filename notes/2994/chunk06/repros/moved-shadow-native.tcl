oo::class create K {method alpha {} {return hit}}
namespace eval shim {}
namespace eval app {
proc obj {args} {return local}
namespace path ::shim
}
K create ::shim::obj
rename ::app::obj ::app::moved
namespace eval app {puts "after=[obj alpha]"}
