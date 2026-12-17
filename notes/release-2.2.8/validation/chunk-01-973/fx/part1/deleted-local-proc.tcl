namespace eval n {
    proc helper {} {return local}
    rename ::n::helper {}
    puts [catch {helper}]
}
