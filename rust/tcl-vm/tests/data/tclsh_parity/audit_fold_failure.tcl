# #3009: a constant expression that fails to fold is logged as its own command.
proc t {body} {
    proc k {} $body
    set script [list catch k m]
    if {[llength [info commands dict]]} {lappend script o}
    eval $script
    puts "$body\n$::errorInfo"
    if {[info exists o] && [dict exists $o -errorstack]} {puts [dict get $o -errorstack]}
}
t {return [expr {1/0}]}
t {expr {1/0}}
t {set x [expr {1/0}]}
t {set z 1; return [expr {1/0}]}
t {if 1 {return [expr {1/0}]}}
t {return [expr {$::tcl_version > 0 ? 1/0 : 2}]}
t {set a 0
return [expr {1/$a}]}
t {return "a[expr {5%0}]"}
t {return [expr {"a"+1}]}
t {return [expr {wide(1/0)}]}
