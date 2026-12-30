proc fill {c t} {upvar #0 $t state; set state(code) [gets $c]}
proc use {t} {upvar #0 $t state; eval $state(code)}
