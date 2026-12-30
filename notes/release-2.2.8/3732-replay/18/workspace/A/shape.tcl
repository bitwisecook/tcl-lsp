namespace eval ::shape::types {}
proc ::shape::wrap {v} {return <$v>}
proc ::shape::add {ns} {namespace eval $ns {namespace import ::shape::wrap}}
namespace eval ::shape {namespace export wrap}
source [file join [file dirname [info script]] types.tcl]
::shape::add ::shape::types
puts [::shape::types::make 1]
