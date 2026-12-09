set out {}
proc row {label script} {
    set code [catch {uplevel #0 $script} m]
    lappend ::out "$label: $code [list $m]"
}
set ::ea(k) global
namespace eval ::e {variable ea; array set ea {k local}}
row element-array-unset {
    upvar #0 ::e::ea(k) eal
    unset ::e::ea
    list [namespace which -variable ::e::ea] [info exists ::e::ea]
}
row element-array-fallback {namespace eval ::e {set ea(k)}}
set ::eb(k) global
namespace eval ::e {variable eb; array set eb {k local}}
row element-unset {
    upvar #0 ::e::eb(k) ebl
    unset ::e::eb(k)
    list [namespace which -variable ::e::eb] [array exists ::e::eb] [info exists ebl]
}
row element-whole-held {
    namespace eval ::e {variable ec; array set ec {k local}}
    upvar #0 ::e::ec(k) ecl
    upvar #0 ::e::ec ecw
    unset ::e::ec
    list [namespace which -variable ::e::ec] [info exists ecw]
}
row element-fresh {
    upvar #0 ::e::ed(k) edl
    namespace which -variable ::e::ed
}
set out [join $out \n]
puts $out
