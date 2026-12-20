oo::class create K {method alpha {} {return hit}}
namespace eval shim {}
K create ::shim::obj
namespace eval app {namespace path ::shim; obj alpha}
::shim::obj destroy
namespace eval app {obj alpha}
