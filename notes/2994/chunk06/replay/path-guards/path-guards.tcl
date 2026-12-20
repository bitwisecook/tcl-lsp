oo::class create K {method alpha {} {return hit}}
namespace eval shim {}
proc uncalled {} {K create ::shim::unmade}
if {0} {K create ::shim::skipped}
K create ::shim::obj
namespace eval app {
namespace path ::shim
obj alpha
::shim::obj alpha
catch {unmade alpha}
catch {skipped alpha}
namespace path {}
obj alpha
}
