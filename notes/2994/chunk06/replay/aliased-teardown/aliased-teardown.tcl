oo::class create K {method alpha {} {return hit}}
namespace eval shim {}
K create ::shim::obj
namespace eval app {namespace path ::shim; obj alpha}
interp alias {} ns {} namespace
ns delete ::shim
namespace eval app {obj alpha}
