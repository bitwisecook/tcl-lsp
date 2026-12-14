foreach operation {
    {namespace c}
    {namespace e}
    {namespace x}
    {namespace path}
    {namespace current}
} {
    puts [list $operation [catch $operation result] $result]
}
