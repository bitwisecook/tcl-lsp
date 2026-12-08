proc read_input {} {
    set value [.user get]
    eval $value
}
set name read_input
catch {$name}
entry .user
read_input
