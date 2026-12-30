proc use {c} {global state; set state(code) [gets $c]; eval $state(code)}
