# tclsh capture.tcl bodies.tcl: each procedure's instructions as tclsh disassembles them.
source [lindex $argv 0]
puts "# tclsh [info patchlevel]"
foreach name [lsort [info procs {b[0-9]*}]] {
    puts "proc $name"
    foreach line [split [tcl::unsupported::disassemble proc $name] \n] {
        if {[regexp {^\s+\((\d+)\) (.*)$} $line -> pc text]} {
            puts "($pc) [string trimright [regsub {\s*#.*$} $text {}]]"
        }
    }
}
