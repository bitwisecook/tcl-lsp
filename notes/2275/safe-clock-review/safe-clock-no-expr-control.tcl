puts [eval {
interp create -safe c
                   set visible [c eval {info commands clock}]
                   set listed [list [llength [lsearch -all -exact [interp aliases c] clock]] \
                                    [llength [lsearch -all -exact [c aliases] clock]]]
                   set described [list [interp alias c clock] [c alias clock]]
                   set target_code [catch {interp target c clock} target]
                   set remove_code [catch {interp alias c clock {}} removed]
                   list $visible $listed $described [list $target_code $target] \
                       [list $remove_code $removed] [c eval {info commands clock}]
}]
