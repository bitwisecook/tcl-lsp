namespace eval ns {
    set x world
    proc up {vn} {upvar 1 $vn v; return $v}
    puts [up x]
}
set x global
set onlyroot root
set a(k) globe
namespace eval ::ns {
    variable a
    set a(k) names
}
proc change {} {
    upvar 1 x caller
    upvar #0 x root
    upvar 1 a(k) element
    lappend caller seen
    lappend element seen
    return [list $caller $root $element]
}
namespace eval ::ns {puts [::change]}
puts [list $x $a(k) $::ns::x $::ns::a(k)]
proc change_scalar {vn} {upvar 1 $vn v; lappend v seen}
proc local {} {set x local; ::change_scalar x; return $x}
puts [local]
proc default_link {name} {upvar $name v; set v}
namespace eval ::ns {puts [list [catch {::default_link onlyroot} message] $message]}
namespace eval ::ns {upvar 0 x here; puts $here}
namespace eval ::caller {namespace eval rel {variable q caller-qualified}}
namespace eval ::callee {
    namespace eval rel {variable q callee-qualified}
    proc link {} {upvar 1 rel::q alias; return $alias}
}
puts [namespace eval ::caller {::callee::link}]
namespace eval ::w {
    proc mk {} {upvar 1 made m; set m created}
    mk
}
puts [list [info exists ::w::made] [info exists ::made]]
namespace eval ::ns {set y nsy}
proc outer {} {set y local; namespace eval ::ns {::ns::up y}}
puts [outer]
proc deep {} {upvar 2 x v; set v}
proc mid {} {set x mid; deep}
namespace eval ::ns {puts [::mid]}
namespace eval ::fresh {puts [list [catch {upvar 0 onlyroot r; set r} m] $m]}
namespace eval ::fresh {upvar 0 newname n; set n made}
puts [list [info exists ::fresh::newname] [info exists ::newname]]
set gx G
namespace eval :: {upvar 0 gx gy}
proc later {} {set gx LOCAL; return $::gy}
puts [list [set gy] [later]]
namespace inscope :: {upvar 0 gx gz}
puts $gz
proc rootzero {} {namespace eval :: {upvar 0 gx gw}; return $::gw}
puts [rootzero]
