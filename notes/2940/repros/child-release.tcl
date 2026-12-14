set inspect {
    set ns_path [catch {namespace path}]
    set trace_info [catch {trace info variable missing}]
    set step [catch {lseq 1 3}]
    list [info tclversion] [package provide Tcl] [expr {0755}] $ns_path $trace_info $step
}
puts [list root [eval $inspect]]
interp create child
puts [list child [interp eval child $inspect]]
interp create {child grandchild}
puts [list grandchild [interp eval {child grandchild} $inspect]]
interp delete child
puts [list root-after [eval $inspect]]
