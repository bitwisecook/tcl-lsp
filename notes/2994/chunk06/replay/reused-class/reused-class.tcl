oo::class create K {method alpha {} {return hit}}
namespace eval shim {}
rename K Old
Old create ::shim::obj
oo::class create K {method alpha {} {return other}}
rename Old {}
namespace eval app {namespace path ::shim; obj alpha}
