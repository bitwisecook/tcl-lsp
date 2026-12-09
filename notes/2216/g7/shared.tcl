proc shared_line {} {
    puts keep; set p again
    set p final
    return $p
}
proc with_comment {} {
    set p again; # keep this comment
    set p final
    return $p
}
proc multiline {} {
    set p [
        expr {1 + 2}
    ]	 
    set p final
    return $p
}
