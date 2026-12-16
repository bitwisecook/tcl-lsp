interp create child
set script {
    set killed [catch {interp cancel {} requested} result options]
    list $killed $result [dict get $options -errorcode]
}
puts [child eval $script]
set script {catch {interp cancel -unwind {} requested}; list unreachable}
set killed [catch {child eval $script} result options]
puts [list $killed $result [dict get $options -errorcode] [child eval {list recovered}]]
