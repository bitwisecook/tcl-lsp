proc read_input {} {
    set value [.user get]
    eval $value
}
catch {read_input}
