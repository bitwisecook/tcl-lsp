namespace eval app {
    proc file {sub path} {return $path}
    proc run {} {
        set raw [gets stdin]
        set f [open [file normalize $raw] w]
        close $f
    }
}
