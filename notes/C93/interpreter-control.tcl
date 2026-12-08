proc when {event body} {uplevel 1 $body}
puts [string le abc]
puts [::string le abc]
when CLIENT_DATA {
    set timestamp 0
    set direct [clock seconds]
    set nested [list [clock seconds]]
    set braced_data [list {]} [clock seconds]]
    if {1} {while {1} {set control [clock scan {1970-01-01 00:00 UTC}]; break}}
    set later [clock format [set timestamp] -format %Y -gmt 1]
    puts [list [string is integer -strict $direct] [llength $nested] [lindex $braced_data 0] $control $later]
}
