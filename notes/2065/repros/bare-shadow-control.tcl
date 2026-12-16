namespace eval n {
    proc format args {return local}
    puts [format %b 5]
}
puts [catch {::format %b 5}]
