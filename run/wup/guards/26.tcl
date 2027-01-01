proc drop {} {unset -nocomplain ::b}
namespace eval :: {
 drop
 puts [expr {[info exists b] ? $b : 0}]
}
