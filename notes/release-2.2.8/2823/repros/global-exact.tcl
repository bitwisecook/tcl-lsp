proc p {} {
    global g
    set g clean
    set ::g [gets stdin]
    eval $g
}
p
