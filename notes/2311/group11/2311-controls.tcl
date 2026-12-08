set x global
set onlyroot root
set a(k) globe
namespace eval ::ns {
    variable x world
    variable a
    set a(k) names
    proc up {vn} {upvar 1 $vn v; return $v}
    set ::original [up x]
}
proc change {} {
    upvar 1 x caller
    upvar #0 x root
    upvar 1 a(k) element
    lappend caller seen
    lappend element seen
    return [list $caller $root $element]
}
proc local {} {set x local; ::change_scalar x; return $x}
proc change_scalar {vn} {upvar 1 $vn v; lappend v seen}
proc default_link {name} {upvar $name v; set v}
namespace eval ::ns {
    set ::changed [::change]
    set ::fallback [list [catch {::default_link onlyroot} message] $message]
    upvar 0 x here
    set ::same $here
}
namespace eval ::caller {namespace eval rel {variable q caller-qualified}}
namespace eval ::callee {
    namespace eval rel {variable q callee-qualified}
    proc link {} {upvar 1 rel::q alias; return $alias}
}
set qualified [namespace eval ::caller {::callee::link}]
puts [list $original $changed [local] $x $a(k) $::ns::x $::ns::a(k) $fallback $same $qualified]
namespace eval ::w {
    set fresh 1
    proc mk {} {upvar 1 made m; set m created}
    mk
}
puts [list [info exists ::w::made] [expr {[info exists ::w::made] ? $::w::made : {}}] [info exists ::made]]
