proc read_input {} {
    set value [.user get]
    eval $value
}
entry .user
read_input
