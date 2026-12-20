oo::class create Base {method alpha {} {return hit}}
oo::class create Kid {superclass Base}
oo::class create K {method alpha {} {return hit}}
namespace eval shim {}
Kid create ::shim::child
K create ::shim::original
rename K {}
rename Base {}
namespace eval app {
namespace path ::shim
catch {original alpha}
catch {child alpha}
}
proc K args {}
rename K {}
