namespace eval ::rel {variable q rootrel}
proc ::link {} {upvar 1 rel::q alias; return $alias}
namespace eval ::x {proc caller {} {::link}}
puts P:[catch {::x::caller} m]:$m
# child exists in caller ns but lacks the var: 8.x alt search?
namespace eval ::y {namespace eval rel {}; proc caller {} {::link}}
puts Q:[catch {::y::caller} m]:$m
puts Q2:[list [info exists ::y::rel::q] [info exists ::rel::q]]
# old-code-correct case: caller frame global
proc gcaller {} {::link}
puts R:[catch gcaller m]:$m
