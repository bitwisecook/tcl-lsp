#!/bin/bash
# LSP settled diagnostics (language id tcl-irule) on a subset, fixed and base servers
V=/home/user/audit/notes/release-2.2.8/validation/chunk-14-3010; cd $V/lsp
P=/home/user/tcl-lsp/.claude/skills/tcl-probe/tcl_probe.py
for id in c141_if_eq_0_c c141_if_eq_0_t c141_switch_glob_0_c c141_while_lt_0_c c141_if_strmatch_0_c c141_proc_cond_0_c c141_array_0_c c141_static_racy_eq_c c141_if_ternary_0_c c141_elseif_0_c c141_unset_before_c c141_later_0_c c141_if_quoted_eq_0_c c141b_loop_while_set_c c141b_bind_foreach_c c149_a01_plain c149_a19_switch_subject c149_a21_foreach c149_a25_inner_braced c149_a52_two_events c149_a43_mutual_called c149_a42_self_rec_uncalled; do
  src=$V/fixtures/$id.irul; [ -f $src ] || src=$V/fixtures2/$id.irul
  mkdir -p ws2/$id; cp $src ws2/$id/
  for b in fixed base; do
    case $b in fixed) S=/home/user/rc/target/debug/tcl-lsp-server;; base) S=/home/user/rc4/target/debug/tcl-lsp-server;; esac
    timeout 200 python3 $P lsp diagnostics ws2/$id/$id.irul --settle --language-id tcl-irule --server-bin $S --json > l-$b-$id.json 2> l-$b-$id.err
  done
done
echo done > lsp-done
