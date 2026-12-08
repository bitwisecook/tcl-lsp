proc read_input {} {
    set value [.user get]
    eval $value
}
catch {.user get}
entry .user
read_input
