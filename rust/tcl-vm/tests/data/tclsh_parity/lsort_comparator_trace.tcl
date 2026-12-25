# An lsort comparator that fails keeps its own trace and names the comparator command.
proc go s {catch {uplevel 1 $s} m; puts "$m|$::errorInfo|$::errorCode"}
proc cmp {a b} {error "cmp:$a" }
go {lsort -command cmp {b a}}
go {lsort -command nosuch {b a}}
