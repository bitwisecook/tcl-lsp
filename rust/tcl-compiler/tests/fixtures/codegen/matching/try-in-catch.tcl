proc caught {x} {catch {try {foo $x} on error {m} {bar $m}} r}
