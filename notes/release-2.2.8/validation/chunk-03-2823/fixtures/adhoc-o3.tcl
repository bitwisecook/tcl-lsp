proc p {} {
    set ::g CLEAN
    global g
    set ::g [gets stdin]
    set g CLEAN
    eval $g
}
p
