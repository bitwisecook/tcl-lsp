source [lindex $argv 1]
source [lindex $argv 0]
foreach token {! not ~ + - && and} {
    puts [list prefix $token [::tmm::expr_ops::_tight_prefix_symbol $token]]
}
foreach form {
    {!0 contains "1"}
    {not 0 starts_with "1"}
    {not (0 contains "1")}
    {1 or 0 and 0}
    {~0 contains "1"}
} {
    set rewritten [::tmm::expr_ops::rewrite_expr $form]
    set code [catch [list expr $rewritten] result]
    puts [list expr $form $rewritten $code $result]
}
