proc capture {operation} {
    set rc [catch {uplevel 1 $operation} value]
    if {$rc} {return [list $rc $value $::errorCode]}
    return [list $rc $value]
}
set value "\u4e2d"
set bytes [binary format H* 81]
foreach profile {default strict replace tcl8} {
    set args [list cp1252]
    if {$profile ne "default"} {set args [linsert $args 0 -profile $profile]}
    set from [list encoding convertfrom]
    set to [list encoding convertto]
    foreach arg $args {lappend from $arg; lappend to $arg}
    lappend from $bytes
    lappend to $value
    puts [list $profile from [capture {set text [eval $from]; binary scan [encoding convertto utf-8 $text] H* hex; set hex}]]
    puts [list $profile to [capture {binary scan [eval $to] H* hex; set hex}]]
}
