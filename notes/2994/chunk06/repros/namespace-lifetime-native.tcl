oo::class create K {method alpha {} {return hit}}
namespace eval shim {}
K create ::shim::obj
namespace eval app {
namespace path ::shim
puts "before=[obj alpha]"
}
namespace delete ::shim
namespace eval app {puts "after=[catch {obj alpha} error]|$error"}
