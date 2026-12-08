set onlyroot root
namespace eval ::fresh {puts [list [catch {upvar 0 onlyroot r; set r} m] $m]}
namespace eval ::fresh {upvar 0 newname n; set n made}
puts [list [info exists ::fresh::newname] [info exists ::newname]]
set child [interp create]
$child eval {namespace eval ns {set v scoped}; set v root}
$child hide upvar
$child invokehidden -namespace ::ns upvar 0 v link
puts [$child eval {namespace eval ::ns {set link}}]
