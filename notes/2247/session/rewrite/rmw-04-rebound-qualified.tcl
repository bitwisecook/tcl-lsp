namespace eval ::user {}
proc ::user::with {name body} { return "user:$name" }
proc p {} {
    set d {a 1}
    return [::user::with d {puts $a}]
}
puts [p]
