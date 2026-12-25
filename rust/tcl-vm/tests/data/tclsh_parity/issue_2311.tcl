# #2311: runtime/rust: `upvar 1` from a procedure called inside `namespace eval` cannot read the namespace-eval frame's variable
namespace eval ns {
    set x world
    proc up {vn} {upvar 1 $vn v; return $v}
    puts [up x]
}
