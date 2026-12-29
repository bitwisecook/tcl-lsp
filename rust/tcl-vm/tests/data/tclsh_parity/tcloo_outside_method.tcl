# `self` and `next` in an object's namespace, outside its methods.
if {[info commands ::oo::class] eq {}} {puts none; exit}
oo::class create F {method a {} {apply [list {} {set r {}; foreach c {self {self class} next {next 1} {nextto F}} {lappend r [catch $c m] $m $::errorCode}; join $r \n} [namespace current]]}
 method b {} {namespace eval [self namespace] {set r {}; foreach c {self {self class} next {next 1} {nextto F}} {lappend r [catch $c m] $m $::errorCode}; join $r \n}}
 method c {} {apply [list {} {self} [namespace current]]}
 method d {} {apply [list {} {next} [namespace current]]}
}
F create f; puts [f a]; puts [f b]; catch {f c} m o; puts $m\n[dict get $o -errorinfo]; catch {f d} m o; puts $m\n[dict get $o -errorinfo]
foreach c {self next {nextto F}} {puts [catch $c m]$m$errorCode}
namespace eval [info object namespace f] {puts [catch self m]$m; proc pp {} {self}; puts [catch pp m]$m}
