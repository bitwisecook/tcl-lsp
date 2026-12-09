use std::collections::BTreeMap;

use tcl_compiler::compilation_unit::CompilationUnit;
use tcl_compiler::ir::{Script, Statement};
use tcl_compiler::var_escape::types::ProcEscapeSummary;
use tcl_compiler::var_escape::{EscapeTag, analyse_var_escape_cu_with_registry, assign_local_slots};
use tcl_lexer::Span;
use tcl_registry::CommandRegistry;
use tcl_registry::model::ingress::static_context_for;

const DIALECTS: [&str; 21] = [
    "bpf", "expect", "f5-bigip", "f5-iapps", "f5-irules", "f5-tmsh", "jim", "spectcl", "sslictcl",
    "tcl8.4", "tcl8.5", "tcl8.6", "tcl9.0", "tcl9.1", "cadence-eda-tcl", "intel-quartus-eda-tcl",
    "mentor-eda-tcl", "microchip-libero-eda-tcl", "synopsys-eda-tcl", "tk", "xilinx-eda-tcl",
];

fn script(cmd: &str, args: &[String]) -> Script {
    Script::from_statements(vec![
        Statement::AssignConst {
            span: Span::new(0, 0),
            name: "x".into(),
            value: "1".into(),
            name_braced: false,
            value_span: None,
        },
        Statement::Call {
            span: Span::new(0, 0),
            command: cmd.into(),
            canonical_command: None,
            args: args.to_vec(),
            defs: Vec::new(),
            reads: Vec::new(),
            reads_own_defs: false,
            safe_on_uninit: false,
            tokens: None,
            foreach_groups: None,
        },
    ])
}

fn shapes(registry: &CommandRegistry, name: &str) -> Vec<Vec<String>> {
    let mut heads: Vec<Vec<String>> = vec![Vec::new()];
    for spec in registry.specs(name) {
        for sub in spec.subcommands {
            heads.push(vec![sub.name.to_owned()]);
        }
    }
    heads.sort();
    heads.dedup();
    let mut out = Vec::new();
    for head in heads {
        for n in 0..=3 {
            let mut words = head.clone();
            words.extend(std::iter::repeat_n("x".to_owned(), n));
            out.push(words);
        }
    }
    out
}

fn tcl_word(word: &str) -> String {
    if word.chars().all(|c| c.is_ascii_alphanumeric() || "-_:.".contains(c)) && !word.is_empty() {
        word.to_owned()
    } else {
        format!("{{{word}}}")
    }
}

#[test]
fn sweep_slot_resolution_registry() {
    let blind = tcl_registry::default_registry();
    let eligible = ProcEscapeSummary::default();
    let mut direct: BTreeMap<String, usize> = BTreeMap::new();
    let mut rows = Vec::new();
    let mut product = Vec::new();
    let mut total = 0usize;
    for dialect in DIALECTS {
        let registry = static_context_for(dialect).commands();
        let mut names: Vec<&str> = registry.command_names().collect();
        names.sort_unstable();
        for name in names {
            for args in shapes(registry, name) {
                total += 1;
                let body = script(name, &args);
                let old = assign_local_slots(&body, &eligible, &[], blind).contains_key("x");
                let new = assign_local_slots(&body, &eligible, &[], registry).contains_key("x");
                if old == new {
                    continue;
                }
                *direct.entry(dialect.to_owned()).or_default() += 1;
                let words: Vec<String> = args.iter().map(|w| tcl_word(w)).collect();
                let src = format!(
                    "proc p {{}} {{\n    set x 1\n    {} {}\n    set x\n}}\n",
                    tcl_word(name),
                    words.join(" ")
                );
                let cu = CompilationUnit::build_for(&src, registry, false);
                let escape = analyse_var_escape_cu_with_registry(&cu, true, registry);
                let Some(summary) = escape.get("::p") else {
                    rows.push(format!("{dialect}\t{name} {}\told={old}\tnew={new}\tno ::p", args.join(" ")));
                    continue;
                };
                let proc = cu.ir_module.procedures.get("::p").expect("::p");
                let pipe_old = assign_local_slots(&proc.body, summary, &proc.params, blind).contains_key("x");
                let pipe_new = summary.local_slots.contains_key("x");
                let frame = summary.tags.get("x") == Some(&EscapeTag::Frame);
                let gated = summary.dynamic_barrier() || summary.has_fallback();
                let line = format!(
                    "{dialect}\t{name} {}\tdirect old={old} new={new}\tpipeline old={pipe_old} new={pipe_new}\tframe={frame}\tbarrier|fallback={gated}\tcall_fallback={}",
                    args.join(" "),
                    summary.has_call_fallback()
                );
                if pipe_old != pipe_new && !frame && !gated {
                    product.push(line.clone());
                }
                rows.push(line);
            }
        }
    }
    let dir = std::env::var("SWEEP_OUT").unwrap_or_else(|_| "/tmp".into());
    std::fs::write(format!("{dir}/sweep-rows.tsv"), rows.join("\n") + "\n").unwrap();
    std::fs::write(format!("{dir}/sweep-product.tsv"), product.join("\n") + "\n").unwrap();
    println!("total shapes {total}; direct differences {direct:?}; pipeline-relevant {}", product.len());
}
