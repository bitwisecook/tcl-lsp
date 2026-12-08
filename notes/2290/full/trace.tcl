proc traceStep {cmd op} {
    if {[lindex $cmd 0] in {::tclmeasure::FindDerivWhen ::tclmeasure::MinMaxPPMinAtMaxAt}} {
        puts [list reached $cmd]
    }
}
trace add execution ::tclmeasure::measure enterstep traceStep
