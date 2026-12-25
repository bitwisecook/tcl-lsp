# `pid`: a number, nothing for a channel that is no pipeline, and its errors.
# What the host calls itself; 8.4 takes the user's name from `USER`.
foreach {label script} {
    alone    {string is integer -strict [pid]}
    same     {string equal [pid] [pid]}
    standard {pid stdout}
    file     {set f [open /dev/null]; set r [pid $f]; close $f; set r}
    unknown  {pid nochannel}
    many     {pid a b}
    host     {expr {[string length [info hostname]] > 0}}
    host-two {info hostname x}
    user     {expr {$tcl_version eq "8.4" || [string length $tcl_platform(user)] > 0}}
} {
    set status [catch $script result]
    puts [list $label $status $result [expr {$status ? $::errorCode : {}}]]
}
