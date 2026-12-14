if {[package vcompare [info tclversion] 9.1] >= 0} {
    interp create child
    interp eval child {set arr(k) 1; set scalar 1}
    foreach script {{interp set child arr} {interp set child arr 2} {child set scalar(k)} {child set arr(k)}} {
        set ::errorCode NONE
        set status [catch $script result]
        puts [list $status $result $::errorCode]
    }
    interp delete child
}
