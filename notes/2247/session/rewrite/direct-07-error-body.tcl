proc p {} {
    set d {a 1}
    catch {::tcl::dict::with d {set a 5; error boom}} msg
    return [list $msg $d]
}
puts [p]
