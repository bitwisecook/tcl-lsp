proc show {label frame} {
    set result [list $label [dict get $frame type]]
    if {[dict exists $frame line]} {lappend result [dict get $frame line]}
    if {[dict exists $frame file]} {lappend result [file tail [dict get $frame file]]}
    puts $result
}
oo::class create C
interp alias {} def {} oo::define C
interp alias {} prefixed {} oo::define C method
interp alias {} chained {} prefixed
def method original {} {return [info frame 0]}
prefixed pref {} {return [info frame 0]}
chained both {} {return [info frame 0]}
set body {return [info frame 0]}
def method dynamic {} $body
oo::define C method directDynamic {} $body
set obj [C new]
foreach method {original pref both dynamic directDynamic} {show $method [$obj $method]}
