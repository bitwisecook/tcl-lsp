proc check_missing {label script} {
    set status [catch {uplevel 1 $script} result]
    puts [list $label $status $result $::errorCode]
}
set released 1
unset released
check_missing removed {set released}
namespace eval ::cells {
    variable reserved
    check_missing declared {set reserved}
}
proc check_links {} {
    upvar #0 unseen target
    check_missing linked {set target}
}
check_links
check_missing held {set unseen}
