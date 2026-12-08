proc row {label script} {
    set code [catch {uplevel #0 $script} m]
    puts "$label: $code [list $m]"
}
namespace eval ::rel { variable q global }
namespace eval ::x::rel {}
row review {
    upvar #0 ::x::rel::q link
    namespace eval ::x {set rel::q local}
    list $link $::rel::q [info exists ::x::rel::q]
}
namespace eval ::y::rel {}
row info-vars-undefined {
    upvar #0 ::y::rel::q ylink
    list [info vars ::y::rel::*] [info exists ::y::rel::q] [info exists ylink]
}
row read-through-fallback {
    namespace eval ::y {set rel::q}
}
namespace eval ::z::rel {}
proc mk {} {
    upvar #0 ::z::rel::q zl
    return [info vars ::z::rel::*]
}
row proc-link {list [mk] [info vars ::z::rel::*] [namespace eval ::z {set rel::q}]}
namespace eval ::w::rel {}
row local-qualified {
    upvar 0 ::w::rel::q wl
    namespace eval ::w {set rel::q fromw}
    list $wl $::rel::q
}
namespace eval ::v {}
row unqualified-fallback {
    upvar #0 ::v::gx vlink
    set ::gx global
    namespace eval ::v {set gx}
}
