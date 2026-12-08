namespace eval app {
    proc file {sub path} {return $path}
    proc run {} {
        set f [open [file normalize [gets stdin]] w]
        close $f
    }
}
