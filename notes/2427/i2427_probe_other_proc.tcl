proc read_input {} {
    set value [.user get]
    eval $value
}
proc early {} {
    .user get
}
catch {early}
entry .user
read_input
