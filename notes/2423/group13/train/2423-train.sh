REVERT="rust/tcl-registry/src/registry.rs rust/tcl-registry/src/private_tcl_namespaces.rs rust/tcl-compiler/src/command_binding.rs"
REVERT_FROM=1186c9e98e
RED="-p tcl-cli --test cli opt_keeps_a_proc_whose_nested_ensemble_implementation_was_replaced
-p tcl-cli --test cli opt_folds_a_proc_in_a_core_ensemble_namespace_only_where_it_exists"
AFTER="mkdir -p $S/c2423/train; bash $S/after-2423-seed.sh target/debug/tcl $S/c2423/train/seed > $S/c2423/train/seed.txt 2>&1; python3 $S/after-2423-nested.py target/debug/tcl $S/c2423/train/nested > /dev/null; python3 $S/after-2423.py target/debug/tcl $S/c2423/train/v > /dev/null; cargo xtask value-transfers --check && cargo xtask registry-axes --check"
SUITES="tcl-registry tcl-compiler tcl-cli"
