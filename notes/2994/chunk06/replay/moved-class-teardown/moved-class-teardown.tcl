oo::class create K {method alpha {} {return hit}}
namespace eval makers {}
namespace eval shim {}
rename K ::makers::Moved
::makers::Moved create ::shim::obj
namespace eval app {namespace path ::shim; obj alpha}
namespace delete ::makers
namespace eval app {obj alpha}
