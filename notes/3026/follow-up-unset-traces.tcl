proc recordUnset {name1 name2 op} {
    lappend ::callbacks [list $name2 $op]
}
set callbacks {}
trace add variable explicit(shell) unset recordUnset
set h [array startsearch explicit]
set code [catch {unset explicit(shell)} message]
puts [list explicit $code $message $callbacks [trace info variable explicit(shell)]]
puts [list search [catch {array anymore explicit $h} message] $message]
set callbacks {}
trace add variable whole(shell) unset recordUnset
unset whole
puts [list whole $callbacks [array exists whole]]
