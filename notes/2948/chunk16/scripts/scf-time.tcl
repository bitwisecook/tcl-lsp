set t0 [clock clicks -milliseconds]
source [file join $::env(TCL_LSP) rust/tcl-irule-test/tcl/scf_loader.tcl]
set t1 [clock clicks -milliseconds]
set scf ""
for {set i 0} {$i<200} {incr i} { append scf "ltm snatpool /Common/sp_$i {\n    members {\n        /Common/10.0.5.1 { }\n    }\n}\nltm virtual /Common/vs_$i {\n    destination /Common/10.0.0.1:80\n    source-address-translation {\n        pool /Common/sp_$i\n        type snat\n    }\n}\n" }
set t2 [clock clicks -milliseconds]
::scf::load_string $scf
set t3 [clock clicks -milliseconds]
array set info [::scf::virtual_server_info /Common/vs_7]
puts stderr "source [expr {$t1-$t0}] ms, load [expr {$t3-$t2}] ms, lookup [expr {[clock clicks -milliseconds]-$t3}] ms"
puts "$info(snat_type) $info(snatpool) [llength [::scf::list_virtual_servers]]"
