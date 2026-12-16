set variables "message \{options"
proc run {variables} {
    set ::visited no
    set status [catch {
        try {set ::visited yes; error boom} on error $variables {return $message}
    } result]
    return [list $status $result $::visited]
}
puts [run $variables]
puts [run {message options}]
set side no
set vars "message \{options"
set rc [catch {try {set side yes; error boom} on error $vars {set ::selected yes}} result options]
puts [list malformed_on $rc $result $side [info exists selected] [dict get $options -errorcode]]
set side no
set rc [catch {try {set side yes; set side} on error $vars {set ::selected yes}} result]
puts [list malformed_unselected $rc $result $side [info exists selected]]
set side no
set fin no
set rc [catch {try {set side yes; error boom {} {MY ERR}} trap {MY ERR} $vars {set ::selected yes} finally {set ::fin yes}} result]
puts [list malformed_trap $rc $result $side [info exists selected] $fin]
set side no
set fin no
set rc [catch {try {set side yes; error boom {} {MY ERR}} trap {MY ERR} {message options extra} {list $message [info exists extra]} finally {set ::fin yes}} result]
puts [list trap_finally_control $rc $result $side [info exists extra] $fin]
set side no
set rc [catch {try {set side yes; error boom} on error {message options extra} {list $message [info exists extra]}} result]
puts [list over_two_control $rc $result $side [info exists extra]]
set side no
set rc [catch {try {set side yes; error boom} on error "message \{options" {set ::selected yes}} result]
puts [list malformed_literal $rc $result $side [info exists selected]]
