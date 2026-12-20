oo::class create K {method alpha {} {return hit}}
namespace eval shim {}
K create ::shim::obj
namespace eval app {namespace path ::shim; obj alpha}
K destroy
namespace eval app {obj alpha}
