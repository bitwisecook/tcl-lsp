set results {}
proc record {label frame} {
    lappend ::results [list $label [dict get $frame type] [dict get $frame line]]
}
interp alias {} pause {} yield
interp alias {} run {} eval
proc steps {} {
    pause {a literal}
    pause {another literal}
    record coroutine [info frame 0]
    return done
}
run {
    coroutine first steps
    coroutine second steps
    first
    record nested [info frame 0]
}
second
rename first {}
run {
    record after [info frame 0]
}
run {second}
oo::class create C
interp alias {} define {} oo::define C
define method where {} {return [info frame 0]}
record method [[C new] where]
set results
