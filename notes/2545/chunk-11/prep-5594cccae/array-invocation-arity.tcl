proc compiled_set {} {array set a}
proc compiled_exists {} {array exists}
proc compiled_size {} {array size a extra}
proc compiled_unset {} {array unset a p extra}
proc compiled_default {} {array default set a}
foreach {label script} {
    qualified-set {::tcl::array::set a}
    qualified-exists {::tcl::array::exists}
    qualified-size {::tcl::array::size a extra}
    qualified-unset {::tcl::array::unset a p extra}
    qualified-default {::tcl::array::default set a}
    compiled-set {compiled_set}
    compiled-exists {compiled_exists}
    compiled-size {compiled_size}
    compiled-unset {compiled_unset}
    compiled-default {compiled_default}
} {
    set code [catch $script message]
    puts [list $label $code $message]
}
