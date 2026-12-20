oo::class create K {method alpha {} {return hit}}
namespace eval shim {}
K create ::shim::obj
namespace eval app {
namespace path ::shim
obj alpha
}
namespace delete ::shim
namespace eval app {catch {obj alpha}}
namespace eval shim {}
K create ::shim::obj
namespace eval app {
catch {obj alpha}
namespace path ::shim
obj alpha
}
