# Each way a procedure reaches its caller, from a procedure that no call has
# run yet: in the file's own commands, and between two such procedures.
proc show {label args} {puts [concat [list $label] $args]}

# upvar: the variable, one the caller never sets, an element, a deletion.
proc by_upvar {} {upvar 1 count count; incr count}
set count 1
by_upvar
if {$count == 1} {show upvar stale} else {show upvar $count}
proc uses_upvar {} {
    set count 1
    by_upvar
    if {$count == 1} {return stale}
    return $count
}
show upvar_in_proc [uses_upvar]
proc other_level {} {upvar 2 deep deep; append deep +}
proc between {} {other_level}
set deep a
between
show upvar_2 $deep

# global and a qualified name.
set mode first
proc by_global {} {global mode; set mode second}
by_global
switch $mode {first {show global stale} second {show global second}}
proc by_name {} {set ::mode third}
proc uses_global {} {
    global mode
    set mode local
    by_name
    return $mode
}
show global_in_proc [uses_global]

# uplevel: a script, and a script that the caller passes.
proc by_uplevel {} {uplevel 1 {set hidden changed}}
set hidden same
by_uplevel
if {[string equal $hidden same]} {show uplevel stale} else {show uplevel $hidden}
proc uses_uplevel {} {set hidden same; by_uplevel; return $hidden}
show uplevel_in_proc [uses_uplevel]
proc run script {uplevel 1 $script}
proc passes {} {set n 1; run {incr n 4}; return $n}
show passed_script [passes]

# A trace that a procedure puts on its caller's variable.
proc on_write {name element op} {upvar 1 $name value; set value "traced $value"}
proc add_trace {} {uplevel 1 {trace add variable watched write on_write}}
add_trace
set watched 1
show trace $watched
proc uses_trace {} {add_trace; set watched 2; return $watched}
show trace_in_proc [uses_trace]
proc on_read {name element op} {upvar 1 $name value; incr value}
proc add_read {} {uplevel 1 {trace add variable seen read on_read}}
set seen 1
add_read
show trace_read $seen $seen

# return -code: each code ends something in the caller.
proc code how {return -code $how from_code}
proc after_return {} {code return; return not_reached}
show return [after_return]
proc after_error {} {code error; return not_reached}
show error [catch after_error message] $message
set passes {}
foreach i {1 2 3 4} {
    if {$i == 2} {code continue}
    if {$i == 4} {code break}
    lappend passes $i
}
show loop $passes
proc loop {} {
    set seen {}
    for {set i 0} {$i < 9} {incr i} {
        if {$i == 1} {code continue}
        if {$i == 3} {code break}
        lappend seen $i
    }
    list $seen $i
}
show loop_in_proc [loop]
proc odd_code {} {code 9; return not_reached}
show other [catch odd_code message] $message

# The value of a call, and a variable that a call has unset.
proc gone {} {uplevel 1 {unset target}}
set target 1
gone
show unset [info exists target] [catch {set target} message] $message
