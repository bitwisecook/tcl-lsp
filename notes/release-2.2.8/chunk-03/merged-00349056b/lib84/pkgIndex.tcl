# Stand-ins for Tcl 8.4, which Tcllib 2.0 does not support: each changes the named variable.
package ifneeded htmlparse 1 {namespace eval htmlparse {}; proc htmlparse::parse {args} {upvar 1 [lindex $args 3] v; set v {}}; package provide htmlparse 1}
package ifneeded struct::list 1 {namespace eval struct {}; proc struct::list {sub n} {upvar 1 $n v; set r [lindex $v 0]; set v [lrange $v 1 end]; return $r}; package provide struct::list 1}
package ifneeded cmdline 1 {namespace eval cmdline {}; proc cmdline::getopt {n o a b} {upvar 1 $n v $a x $b y; set x v; set y 1; set v [lrange $v 1 end]; return 1}; package provide cmdline 1}
