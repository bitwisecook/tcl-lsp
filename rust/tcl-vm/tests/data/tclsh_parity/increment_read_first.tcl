# 8.4 reads the increment before it looks for the element.
proc increments {} {
    set key 1
    set there(2) 1
    foreach script {
        {incr missing(1) x} {incr missing($key) x} {incr there(1) x}
        {incr there(1) 1.5} {incr scalar(1) x} {incr missing x}
    } {
        set scalar 1
        puts [list $script [catch $script message] $message]
    }
    puts [list [catch {incr missing(1) x} message] $message]
    puts [list [catch {incr missing($key) x} message] $message]
    puts [list [catch {incr there(1) x} message] $message]
    puts [list [catch {incr scalar(1) x} message] $message]
    puts [list [catch {incr absent(1) 1} message] $message]
}
increments
