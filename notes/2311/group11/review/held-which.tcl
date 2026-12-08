proc row {label script} {
    set code [catch {uplevel #0 $script} m]
    puts "$label: $code [list $m]"
}
namespace eval ::q {}
row which-held {
    upvar #0 ::q::u ul
    list [namespace which -variable ::q::u] [info vars ::q::*] [info exists ::q::u]
}
row which-released {
    unset -nocomplain ul
    proc mk {} {upvar #0 ::q::r rl; namespace which -variable ::q::r}
    list [mk] [namespace which -variable ::q::r]
}
row unset-link {
    upvar #0 ::q::s sl
    set sl 1
    unset sl
    list [namespace which -variable ::q::s] [info exists ::q::s] [info vars ::q::*]
}
row redirect {
    namespace eval ::p::rel {}
    namespace eval ::rel {variable t global}
    upvar #0 ::p::rel::t tl
    upvar #0 ::rel::t tl
    namespace eval ::p {set rel::t}
}
row global-held {
    proc g {} {global nog; namespace eval ::q {set nog viaq}; set nog}
    list [g] [info exists ::q::nog]
}
