proc foo0 {} {}
namespace eval ::t1 {proc foo1 {} {}}
namespace eval ::t3 {namespace path ::t1; puts [lsort [info commands foo*]]}
