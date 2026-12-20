oo::class create K {method alpha {} {return hit}}
oo::class create R {method alpha {} {return hit}}
oo::class create F {constructor {} {error abort}}
namespace eval shim {}
K create ::shim::deleted
R create ::shim::kept
rename K {}
rename R Renamed
catch {F create ::shim::failed}
namespace eval app {
namespace path ::shim
puts "deleted=[catch {deleted alpha} error]|$error"
puts "failed=[catch {failed alpha} error]|$error"
puts "kept=[kept alpha]"
}
