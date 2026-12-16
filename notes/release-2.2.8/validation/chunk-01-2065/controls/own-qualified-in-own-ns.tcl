namespace eval n {
    proc ::n::format args {return local}
    puts [format %b 5]
}
puts [catch {format %b 5}] ;# BUILTIN
puts [n::format %b 6]
