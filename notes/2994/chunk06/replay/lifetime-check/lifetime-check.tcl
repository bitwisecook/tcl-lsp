oo::class create K {method alpha {} {return hit}}
namespace eval shim {}
namespace eval app {
namespace path ::shim
catch {obj alpha}
K create ::shim::obj
obj alpha
rename ::shim::obj ::shim::moved
catch {obj alpha}
moved alpha
K create ::shim::obj
obj alpha
}
