proc fill {c} {global state; set state(code) [gets $c]}
proc use {} {global state; eval $state(code)}
