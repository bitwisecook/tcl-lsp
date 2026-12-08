proc parse {props sat_props} {
    set snat_type ""
    set snatpool ""
    foreach {k v} $props {
        switch -exact -- $k {
            pool { set pool $v }
            source-address-translation {
                puts [list entered $sat_props]
                foreach {sk sv} $sat_props {
                    puts [list inner $sk $sv]
                    if {$sk eq "type"} { set snat_type $sv }
                    if {$sk eq "pool"} { set snatpool $sv }
                }
            }
        }
    }
    return [list $snat_type $snatpool]
}
puts [parse {pool direct source-address-translation value} {type snat pool /Common/sp_out}]
