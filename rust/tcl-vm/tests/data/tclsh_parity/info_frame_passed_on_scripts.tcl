# A literal script keeps the line it was written on while procedures pass it
# on, through `uplevel`, `{*}` and lists, as tcltest does with a test body.
if {[package vcompare [package present Tcl] 8.5] < 0} {puts "no info frame"; exit}
proc show {title} {
    puts "$title: [dict remove [p] file cmd]"
    proc p {} {info frame 0}
}
proc run {body} {uplevel 1 $body}
proc by-list {body} {uplevel 1 [list run $body]}
proc by-args {args} {uplevel 1 [list run {*}$args]}
proc by-variable {body} {
    set script [list run $body]
    catch {uplevel 1 $script}
}
proc by-option {args} {
    array set option $args
    foreach name [array names option] {
	set [string trimleft $name -] $option($name)
    }
    uplevel 1 [list run $body]
}
proc by-level {body} {uplevel #0 [list by-args $body]}
proc by-copy {body} {uplevel 1 [list run "$body "]}
proc by-eval {args} {eval $args}
proc by-element {args} {uplevel 1 [list run [lindex $args 0 1]]}
namespace eval inner {
    proc run {args} {uplevel 1 [list by-args {*}$args]}
}
foreach how {by-list by-args by-variable by-level by-copy inner::run} {
    $how {
	proc p {} {
	    info frame 0
	}
    }
    show "$how in a loop"
}
by-list {
    proc p {} {info frame 0}
}
show list
by-args {
    proc p {} {info frame 0}
}
show args
by-variable {
    proc p {} {info frame 0}
}
show variable
by-option -name x -body {
    proc p {} {info frame 0}
}
show option
by-level {
    proc p {} {info frame 0}
}
show level
by-copy {
    proc p {} {info frame 0}
}
show copy
by-eval run {
    proc p {} {info frame 0}
}
show eval
by-element {x {
    proc p {} {info frame 0}
}}
show element
inner::run {
    proc p {} {info frame 0}
}
show namespace
by-list {
    by-args {
	proc p {} {info frame 0}
    }
}
show nested
proc holder {} {
    by-args {
	proc p {} {info frame 0}
    }
}
holder
show procedure
set words [list run {
    proc p {} {info frame 0}
}]
{*}$words
show expanded
{*}{run {
    proc p {} {info frame 0}
}}
show literal
puts [catch {run {*}"\{a"} message]
puts $message
set text "a  b"
puts [list {*}$text $text]
puts [catch {by-args {
    error stop
}}]
puts $errorInfo
