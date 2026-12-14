proc scalar {name} {
    set n 40
    return [incr $name]
}
proc element {name} {
    set a(k) 40
    return [incr ${name}(k)]
}
proc statement {name} {
    set n 40
    incr $name
}
proc literal {} {
    set a(k) 40
    return [incr a(k)]
}
foreach procedure {scalar element statement literal} arguments {n a n {}} {
    set call [linsert $arguments 0 $procedure]
    set status [catch $call result]
    puts [list $procedure $status $result]
}
