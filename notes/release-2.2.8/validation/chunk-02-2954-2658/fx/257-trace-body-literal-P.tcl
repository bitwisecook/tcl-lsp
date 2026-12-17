proc p {} {
trace add execution puts enter {apply {args {puts $x}}}
}
p
