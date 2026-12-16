if {[package vcompare [info tclversion] 8.6] < 0} {
    puts legacy
} else {
    proc cancel_child {} {
        interp cancel child canceled
        error original
    }
    foreach {kind body} {
        inline {catch {catch {alias} inner inneropts} outer outeropts}
        separate-proc {proc inside {} {global inner inneropts; catch {alias} inner inneropts}; catch {inside} outer outeropts}
        separate-eval {catch {eval {catch {alias} inner inneropts}} outer outeropts}
        eval-nested {catch {eval {catch {catch {alias} inner inneropts} inside insideopts}} outer outeropts}
        eval-dynamic {set script {catch {alias} inner inneropts}; catch {eval $script} outer outeropts}
        eval-twice {catch {eval {eval {catch {alias} inner inneropts}}} outer outeropts}
        while {catch {while {1} {catch {alias} inner inneropts; break}} outer outeropts}
        outer-invoked {set command catch; $command {catch {alias} inner inneropts} outer outeropts}
        loop {catch {if {1} {catch {alias} inner inneropts}} outer outeropts}
        nested-try {catch {try {catch {alias} inner inneropts} finally {set cleaned 1}} outer outeropts}
    } {
        interp create child
        interp alias child alias {} cancel_child
        child eval [list proc subject {} "global inner inneropts outer outeropts cleaned; $body"]
        set code [catch {child eval subject} result]
        set marks [child eval {list [info exists inner] [info exists inneropts] [info exists outer] [info exists outeropts] [info exists cleaned] [info exists inside] [info exists insideopts]}]
        puts [list $kind $code $result $marks]
        interp delete child
    }
}
