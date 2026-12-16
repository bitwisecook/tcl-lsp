namespace eval n {
    proc helper args {return helper}
    interp alias {} format {} ::n::helper
    puts [format %b 1]
}
puts [format %b 2]
namespace eval m {puts [format %b 3]}
