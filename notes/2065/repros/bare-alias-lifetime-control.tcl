namespace eval n {
    proc format args {return local}
    interp alias {} format {} ::list
    puts [format %b 1]
}
puts [format %b 2]
namespace eval n {
    interp alias {} format {}
    puts [format %b 3]
}
puts [catch {format %b 4}]
