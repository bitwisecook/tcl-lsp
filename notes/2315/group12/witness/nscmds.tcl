foreach ns {array dict string info file binary encoding chan namespace package} {
    puts [list $ns [lsort [info commands ::tcl::${ns}::*]]]
}
