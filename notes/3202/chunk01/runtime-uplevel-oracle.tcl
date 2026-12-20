namespace eval ::T {}
proc ::helper {} {return done}
proc ::T::up {} {uplevel 1 {foreach x {} {error stop}; proc ::T::helper {} {error stop}}}
::T::up
proc ::T::prefix {} {helper}
puts [list [catch {::T::prefix} result] $result]
