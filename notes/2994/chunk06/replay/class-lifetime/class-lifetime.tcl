oo::class create K {method alpha {} {return hit}}
oo::class create R {method alpha {} {return hit}}
oo::class create F {constructor {} {error abort}}
namespace eval shim {}
K create ::shim::deleted
R create ::shim::kept
rename K {}
rename R Renamed
proc R args {}
rename R {}
catch {F create ::shim::failed}
namespace eval app {
namespace path ::shim
catch {deleted alpha}
catch {failed alpha}
kept alpha
}
