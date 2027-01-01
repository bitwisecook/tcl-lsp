# `subst` runs the commands of a bracket that come before one that cannot be
# parsed, and raises that one's error after them.
foreach template {
    {[append ::log a; append ::log "b]}
    {x[append ::log a; append ::log "b]y}
    {[append ::log a][append ::log b; append ::log "c]}
    {[append ::log "b]}
    {[append ::log a; append ::log [b]}
    {[append ::log a
      append ::log "b]}
    {[break; append ::log "b]}
    {x[append ::log a; break; append ::log "b]y}
    {[append ::log a; error e; append ::log "b]}
    {[append ::log a; append ::log b}
} {
    set log {}
    set code [catch {subst $template} message]
    puts "$code <$message> <$log>"
}
set log {}
puts [catch {subst -nocommands {[append ::log a; append ::log "b]}} message]:$message:$log
