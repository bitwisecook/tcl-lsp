lappend auto_path /workspace/tcl-lsp/tmp/tcllib-2.0/modules/textutil
source /tmp/c5-argparse-source/argparse.tcl
load [lindex $argv 0] Tclmeasure
source /tmp/c5-tclmeasure-source/tclmeasure.tcl
source /tmp/c5-tclmeasure-build90/trace.tcl
set data [dict create x {0 1 2 3} y {0 1 2 3}]
puts [list versions [info patchlevel] [package provide argparse] [package provide tclmeasure]]
puts [list find [catch {::tclmeasure::measure -xname x -data $data -find y -when {-vec y -val 1.5 -cross 1}} result] $result]
puts [list min [catch {::tclmeasure::measure -xname x -data $data -min {-vec y}} result] $result]
puts [list max [catch {::tclmeasure::measure -xname x -data $data -max {-vec y}} result] $result]
