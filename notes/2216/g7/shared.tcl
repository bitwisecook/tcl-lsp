proc multiline {} {
    set p [
        expr {1 + 2}
    ]	 
    set p final
    return $p
}
puts [multiline]
proc shared_line {} {
    puts keep; set p again
    set p final
    return $p
}
puts [shared_line]
proc with_comment {} {
    set p again; # keep this comment
    set p final
    return $p
}
puts [with_comment]
