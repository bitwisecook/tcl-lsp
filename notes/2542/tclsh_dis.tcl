# usage: tclsh tclsh_dis.tcl file.tcl  -- disassembles the procs the file defines, in name order
set before [info procs]
source [lindex $argv 0]
foreach p [lsort [info procs]] {
    if {$p in $before} continue
    puts [tcl::unsupported::disassemble proc $p]
}
