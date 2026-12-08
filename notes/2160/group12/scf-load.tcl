source [file join $::env(TCL_LSP) rust/tcl-irule-test/tcl/scf_loader.tcl]
set scf {ltm snatpool /Common/sp_out {
    members {
        /Common/10.0.5.1 { }
        /Common/10.0.5.2 { }
    }
}
ltm virtual /Common/vs_http {
    destination /Common/10.0.0.1:80
    pool /Common/web_pool
    source-address-translation {
        pool /Common/sp_out
        type snat
    }
}
}
puts [list blocks [llength [::scf::_extract_blocks $scf]]]
::scf::load_string $scf
puts [list members [::scf::snatpool_members /Common/sp_out]]
array set info [::scf::virtual_server_info /Common/vs_http]
puts [list fields $info(snat_type) $info(snatpool)]
puts [list vs [::scf::list_virtual_servers] [::scf::list_snatpools]]
